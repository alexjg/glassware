//! Wire-up command for resolving WIP annotation IDs and references.
//!
//! This module implements the `wire-up-annotations` command that:
//! 1. Finds all WIP annotations and generates new IDs for them
//! 2. Resolves all WIP references to their target annotations
//! 3. Updates source files with the resolved IDs

use std::collections::HashMap;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::annotation::{
    generate_short_id, AnnotationId, AttributeValue, NodeReference, SourceLocation, SourceSpan,
};
use crate::cli::OutputFormat;
use crate::config::Config;
use crate::graph::Graph;
use crate::project::scan_all_files;

/// Check if we're running in an interactive terminal.
pub fn is_interactive() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

/// A pending update to a source file.
#[derive(Debug, Clone)]
pub struct PendingUpdate {
    /// The file to update.
    pub file_path: PathBuf,
    /// The byte range to replace.
    pub span: SourceSpan,
    /// The original value (for display).
    pub old_value: String,
    /// The new value to write.
    pub new_value: String,
    /// The type of update (annotation ID or reference).
    pub update_type: UpdateType,
    /// Line number where the update occurs (1-based).
    pub line: usize,
    /// Column number where the update occurs (1-based).
    pub column: usize,
}

/// Errors that can occur during wire-up.
#[derive(Debug)]
pub enum WireUpError {
    /// A WIP reference has no matching annotation.
    NoMatch {
        reference: String,
        file: PathBuf,
        line: usize,
    },
    /// A WIP reference matches multiple annotations (non-interactive mode).
    AmbiguousMatch {
        reference: String,
        file: PathBuf,
        line: usize,
        candidates: Vec<String>,
    },
}

// ============================================================================
// JSON Output Types
// ============================================================================

/// The type of update being made.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UpdateType {
    /// Replacing a WIP annotation's id attribute with a generated ID.
    AnnotationId,
    /// Resolving a WIP reference to its target annotation.
    Reference,
}

/// Status of the wire-up operation.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WireUpStatus {
    /// Wire-up completed successfully and changes were applied.
    Success,
    /// Wire-up failed due to errors.
    Error,
    /// Dry run - no changes were applied.
    DryRun,
}

/// Type of error that occurred.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorType {
    /// No matching annotation found for WIP reference.
    NoMatch,
    /// Multiple annotations match the WIP reference.
    Ambiguous,
}

/// Information about a single update in JSON output.
#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    /// The file being updated.
    pub file_path: PathBuf,
    /// Line number (1-based).
    pub line: usize,
    /// Column number (1-based).
    pub column: usize,
    /// The original value being replaced.
    pub old_value: String,
    /// The new value after replacement.
    pub new_value: String,
    /// The type of update.
    pub update_type: UpdateType,
}

/// Information about an error in JSON output.
#[derive(Debug, Clone, Serialize)]
pub struct ErrorInfo {
    /// The type of error.
    pub error_type: ErrorType,
    /// The WIP reference that caused the error.
    pub reference: String,
    /// The file where the error occurred.
    pub file_path: PathBuf,
    /// Line number where the error occurred.
    pub line: usize,
    /// Candidate matches (only present for ambiguous errors).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidates: Option<Vec<String>>,
}

/// Summary statistics for the wire-up operation.
#[derive(Debug, Clone, Serialize)]
pub struct WireUpSummary {
    /// Total number of updates made.
    pub total_updates: usize,
    /// Number of files modified.
    pub files_modified: usize,
    /// Number of WIP annotation IDs that were wired up.
    pub annotations_wired: usize,
    /// Number of WIP references that were resolved.
    pub references_resolved: usize,
}

/// Complete JSON output for the wire-up command.
#[derive(Debug, Clone, Serialize)]
pub struct WireUpOutput {
    /// Status of the operation.
    pub status: WireUpStatus,
    /// List of updates made or to be made.
    pub updates: Vec<UpdateInfo>,
    /// List of errors encountered.
    pub errors: Vec<ErrorInfo>,
    /// Summary statistics.
    pub summary: WireUpSummary,
}

// ============================================================================
// Internal Types
// ============================================================================

/// An ambiguous reference that needs user disambiguation.
#[derive(Debug, Clone)]
pub struct AmbiguousReference {
    /// The WIP reference that was ambiguous.
    pub wip_ref: NodeReference,
    /// The location of the reference in the source file.
    pub location: SourceLocation,
    /// The byte span of the reference value to update.
    pub span: SourceSpan,
    /// The matching candidates with their locations.
    pub candidates: Vec<CandidateMatch>,
}

/// A candidate match for an ambiguous reference.
#[derive(Debug, Clone)]
pub struct CandidateMatch {
    /// The matching node reference.
    pub node_ref: NodeReference,
    /// The resolved annotation ID (if resolved, or new ID for WIP).
    pub id: AnnotationId,
    /// The location of the candidate annotation.
    pub location: SourceLocation,
}

impl std::fmt::Display for WireUpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WireUpError::NoMatch {
                reference,
                file,
                line,
            } => {
                write!(
                    f,
                    "No annotation matches WIP reference '{}' at {}:{}",
                    reference,
                    file.display(),
                    line
                )
            }
            WireUpError::AmbiguousMatch {
                reference,
                file,
                line,
                candidates,
            } => {
                write!(
                    f,
                    "Ambiguous WIP reference '{}' at {}:{} matches multiple annotations:\n  {}",
                    reference,
                    file.display(),
                    line,
                    candidates.join("\n  ")
                )
            }
        }
    }
}

/// Result of the wire-up analysis.
pub struct WireUpResult {
    /// Updates to apply to source files.
    pub updates: Vec<PendingUpdate>,
    /// Errors that prevent wire-up from completing.
    pub errors: Vec<WireUpError>,
    /// Ambiguous references that need user disambiguation.
    pub ambiguous: Vec<AmbiguousReference>,
}

/// Result of resolving a WIP reference.
enum ResolveResult {
    /// Successfully resolved to a single ID.
    Ok(AnnotationId),
    /// No matching annotation found.
    NoMatch,
    /// Multiple matches found - needs disambiguation.
    Ambiguous(Vec<CandidateMatch>),
}

/// Analyze the graph and compute all updates needed to wire up WIP annotations.
///
/// This function:
/// 1. Finds all WIP annotations and generates new IDs for them
/// 2. Finds all WIP references in attributes and resolves them
/// 3. Returns the list of updates, errors, and ambiguous references
pub fn compute_wire_up(graph: &Graph) -> WireUpResult {
    let mut updates = Vec::new();
    let mut errors = Vec::new();
    let mut ambiguous = Vec::new();

    // Step 1: Find all WIP annotations and generate new IDs for them
    // Maps the WIP NodeReference to (newly generated ID, location)
    let mut wip_to_new_id: HashMap<NodeReference, (AnnotationId, SourceLocation)> = HashMap::new();

    for (node_ref, annotations) in graph.nodes_iter() {
        if let NodeReference::Wip { .. } = node_ref {
            // Generate a new ID for this WIP annotation
            let new_id = generate_short_id();
            // Store the location of the first annotation for disambiguation display
            if let Some(first_ann) = annotations.first() {
                wip_to_new_id.insert(
                    node_ref.clone(),
                    (new_id.clone(), first_ann.location.clone()),
                );
            }

            // Create updates for each annotation with this WIP reference
            // (there could be duplicates, but we generate the same ID for all)
            for annotation in annotations {
                // Create an update for each ID span (e.g., begin and end markers)
                for id_span in &annotation.id_spans {
                    let old_value = id_span.value.to_source_string();
                    let new_id_attr = id_span.value.resolve(new_id.clone());
                    let new_value = new_id_attr.to_source_string();

                    updates.push(PendingUpdate {
                        file_path: annotation.location.file_path.clone(),
                        span: id_span.span.clone(),
                        old_value,
                        new_value,
                        update_type: UpdateType::AnnotationId,
                        line: annotation.location.start_line,
                        column: annotation.location.start_column,
                    });
                }
            }
        }
    }

    // Step 2: Find all WIP references in attributes and resolve them
    for annotation in graph.all_annotations() {
        for (_attr_name, attr_value) in &annotation.attributes {
            if let AttributeValue::References(refs) = attr_value {
                for spanned_ref in refs {
                    if let NodeReference::Wip { .. } = &spanned_ref.value {
                        // This is a WIP reference - try to resolve it
                        let result = resolve_wip_reference_with_candidates(
                            &spanned_ref.value,
                            graph,
                            &wip_to_new_id,
                        );

                        match result {
                            ResolveResult::Ok(new_id) => {
                                let old_value = spanned_ref.value.to_source_string();
                                let new_ref = spanned_ref.value.resolve(new_id);
                                let new_value = new_ref.to_source_string();

                                updates.push(PendingUpdate {
                                    file_path: annotation.location.file_path.clone(),
                                    span: spanned_ref.span.clone(),
                                    old_value,
                                    new_value,
                                    update_type: UpdateType::Reference,
                                    line: annotation.location.start_line,
                                    column: annotation.location.start_column,
                                });
                            }
                            ResolveResult::NoMatch => {
                                errors.push(WireUpError::NoMatch {
                                    reference: spanned_ref.value.to_source_string(),
                                    file: annotation.location.file_path.clone(),
                                    line: annotation.location.start_line,
                                });
                            }
                            ResolveResult::Ambiguous(candidates) => {
                                ambiguous.push(AmbiguousReference {
                                    wip_ref: spanned_ref.value.clone(),
                                    location: annotation.location.clone(),
                                    span: spanned_ref.span.clone(),
                                    candidates,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    WireUpResult {
        updates,
        errors,
        ambiguous,
    }
}

/// Resolve a WIP reference to its target annotation ID, returning candidates for ambiguous cases.
///
/// Looks for:
/// 1. An existing resolved annotation with matching prefix
/// 2. A WIP annotation that we're generating a new ID for
fn resolve_wip_reference_with_candidates(
    wip_ref: &NodeReference,
    graph: &Graph,
    wip_to_new_id: &HashMap<NodeReference, (AnnotationId, SourceLocation)>,
) -> ResolveResult {
    // Find all annotations with matching prefix
    let matches = graph.find_by_prefix(wip_ref);

    if matches.is_empty() {
        return ResolveResult::NoMatch;
    }

    // Build list of candidates with their IDs and locations
    let mut candidates: Vec<CandidateMatch> = Vec::new();

    for matched_ref in &matches {
        match matched_ref {
            NodeReference::Resolved { id, .. } => {
                // Get the location from the graph
                let annotations = graph.get_by_reference(matched_ref);
                if let Some(ann) = annotations.first() {
                    candidates.push(CandidateMatch {
                        node_ref: (*matched_ref).clone(),
                        id: id.clone(),
                        location: ann.location.clone(),
                    });
                }
            }
            NodeReference::Wip { .. } => {
                // Get the new ID and location from our mapping
                if let Some((new_id, location)) = wip_to_new_id.get(*matched_ref) {
                    candidates.push(CandidateMatch {
                        node_ref: (*matched_ref).clone(),
                        id: new_id.clone(),
                        location: location.clone(),
                    });
                }
            }
        }
    }

    // If exactly one candidate, return its ID
    if candidates.len() == 1 {
        return ResolveResult::Ok(candidates[0].id.clone());
    }

    // Multiple candidates - needs disambiguation
    ResolveResult::Ambiguous(candidates)
}

/// Apply pending updates to source files.
///
/// Updates are grouped by file and applied in reverse byte order to preserve
/// earlier offsets as later replacements are made.
pub fn apply_updates(updates: Vec<PendingUpdate>) -> std::io::Result<HashMap<PathBuf, usize>> {
    // Group updates by file path
    let mut updates_by_file: HashMap<PathBuf, Vec<PendingUpdate>> = HashMap::new();
    for update in updates {
        updates_by_file
            .entry(update.file_path.clone())
            .or_default()
            .push(update);
    }

    let mut files_modified: HashMap<PathBuf, usize> = HashMap::new();

    // Process each file
    for (file_path, mut file_updates) in updates_by_file {
        // Sort updates by span.start in descending order
        // This ensures earlier byte offsets remain valid as we apply later replacements
        file_updates.sort_by(|a, b| b.span.start.cmp(&a.span.start));

        // Read the file content
        let mut content = std::fs::read_to_string(&file_path)?;

        // Apply each replacement from end to start
        for update in &file_updates {
            content.replace_range(update.span.start..update.span.end, &update.new_value);
        }

        // Write the modified content back
        let mut file = std::fs::File::create(&file_path)?;
        file.write_all(content.as_bytes())?;

        files_modified.insert(file_path, file_updates.len());
    }

    Ok(files_modified)
}

/// Prompt the user to disambiguate an ambiguous reference.
/// Returns Some(index) if user selects a candidate, None if user quits.
fn prompt_disambiguation(ambiguous: &AmbiguousReference) -> Option<usize> {
    println!(
        "\nMultiple annotations match '{}' at {}:{}:\n",
        ambiguous.wip_ref.to_source_string(),
        ambiguous.location.file_path.display(),
        ambiguous.location.start_line
    );

    for (i, candidate) in ambiguous.candidates.iter().enumerate() {
        println!(
            "  {}. {} ({}:{})",
            i + 1,
            candidate.node_ref.to_source_string(),
            candidate.location.file_path.display(),
            candidate.location.start_line
        );
    }

    println!("\nEnter number to select (or 'q' to quit): ");
    io::stdout().flush().ok();

    let stdin = io::stdin();
    let mut input = String::new();
    if stdin.lock().read_line(&mut input).is_err() {
        return None;
    }

    let input = input.trim();
    if input.eq_ignore_ascii_case("q") {
        return None;
    }

    if let Ok(num) = input.parse::<usize>() {
        if num >= 1 && num <= ambiguous.candidates.len() {
            return Some(num - 1);
        }
    }

    eprintln!("Invalid input. Please enter a number between 1 and {} or 'q'.", ambiguous.candidates.len());
    // Retry
    prompt_disambiguation(ambiguous)
}

/// Build a WireUpOutput from the result of compute_wire_up.
fn build_wire_up_output(
    updates: &[PendingUpdate],
    errors: &[WireUpError],
    ambiguous: &[AmbiguousReference],
    status: WireUpStatus,
) -> WireUpOutput {
    // Convert updates to UpdateInfo
    let update_infos: Vec<UpdateInfo> = updates
        .iter()
        .map(|u| UpdateInfo {
            file_path: u.file_path.clone(),
            line: u.line,
            column: u.column,
            old_value: u.old_value.clone(),
            new_value: u.new_value.clone(),
            update_type: u.update_type,
        })
        .collect();

    // Convert errors to ErrorInfo
    let mut error_infos: Vec<ErrorInfo> = errors
        .iter()
        .map(|e| match e {
            WireUpError::NoMatch {
                reference,
                file,
                line,
            } => ErrorInfo {
                error_type: ErrorType::NoMatch,
                reference: reference.clone(),
                file_path: file.clone(),
                line: *line,
                candidates: None,
            },
            WireUpError::AmbiguousMatch {
                reference,
                file,
                line,
                candidates,
            } => ErrorInfo {
                error_type: ErrorType::Ambiguous,
                reference: reference.clone(),
                file_path: file.clone(),
                line: *line,
                candidates: Some(candidates.clone()),
            },
        })
        .collect();

    // Also add ambiguous references as errors in JSON output
    for amb in ambiguous {
        error_infos.push(ErrorInfo {
            error_type: ErrorType::Ambiguous,
            reference: amb.wip_ref.to_source_string(),
            file_path: amb.location.file_path.clone(),
            line: amb.location.start_line,
            candidates: Some(
                amb.candidates
                    .iter()
                    .map(|c| c.node_ref.to_source_string())
                    .collect(),
            ),
        });
    }

    // Calculate summary
    let files_modified: std::collections::HashSet<_> =
        updates.iter().map(|u| &u.file_path).collect();
    // Count unique annotations by (file, line) since an annotation may have multiple ID spans
    let annotations_wired: std::collections::HashSet<_> = updates
        .iter()
        .filter(|u| u.update_type == UpdateType::AnnotationId)
        .map(|u| (&u.file_path, u.line))
        .collect();
    let annotations_wired = annotations_wired.len();
    let references_resolved = updates
        .iter()
        .filter(|u| u.update_type == UpdateType::Reference)
        .count();

    WireUpOutput {
        status,
        updates: update_infos,
        errors: error_infos,
        summary: WireUpSummary {
            total_updates: updates.len(),
            files_modified: files_modified.len(),
            annotations_wired,
            references_resolved,
        },
    }
}

/// Format WireUpOutput as JSON.
fn format_wire_up_json(output: &WireUpOutput) -> String {
    serde_json::to_string_pretty(output).expect("Failed to serialize wire-up output to JSON")
}

/// Run the wire-up command.
pub fn run_wire_up_command(
    root: &Path,
    config: &Config,
    dry_run: bool,
    interactive: bool,
    format: OutputFormat,
) -> anyhow::Result<i32> {
    // Scan all files and build the graph
    let annotations = scan_all_files(root, config)?;
    let graph = Graph::build(annotations, config)?;

    // Compute the updates
    let mut result = compute_wire_up(&graph);

    // For JSON format, we collect everything and output at the end
    let is_json = matches!(format, OutputFormat::Json);

    // Report hard errors (no match)
    if !result.errors.is_empty() {
        if is_json {
            let output = build_wire_up_output(
                &result.updates,
                &result.errors,
                &result.ambiguous,
                WireUpStatus::Error,
            );
            println!("{}", format_wire_up_json(&output));
        } else {
            eprintln!("Errors found during wire-up:\n");
            for error in &result.errors {
                eprintln!("  {}\n", error);
            }
        }
        return Ok(1);
    }

    // Handle ambiguous references
    if !result.ambiguous.is_empty() {
        if is_json {
            // JSON mode: report ambiguous references as errors in the output
            let output = build_wire_up_output(
                &result.updates,
                &result.errors,
                &result.ambiguous,
                WireUpStatus::Error,
            );
            println!("{}", format_wire_up_json(&output));
            return Ok(1);
        } else if interactive {
            // Prompt user to disambiguate each ambiguous reference
            for ambiguous in &result.ambiguous {
                match prompt_disambiguation(ambiguous) {
                    Some(index) => {
                        // User selected a candidate - create update
                        let candidate = &ambiguous.candidates[index];
                        let new_ref = ambiguous.wip_ref.resolve(candidate.id.clone());
                        result.updates.push(PendingUpdate {
                            file_path: ambiguous.location.file_path.clone(),
                            span: ambiguous.span.clone(),
                            old_value: ambiguous.wip_ref.to_source_string(),
                            new_value: new_ref.to_source_string(),
                            update_type: UpdateType::Reference,
                            line: ambiguous.location.start_line,
                            column: ambiguous.location.start_column,
                        });
                    }
                    None => {
                        // User quit - abort without modifying files
                        println!("\nAborted. No files were modified.");
                        return Ok(1);
                    }
                }
            }
        } else {
            // Non-interactive mode - report ambiguous references as errors
            eprintln!("Ambiguous references found (use --interactive to resolve):\n");
            for ambiguous in &result.ambiguous {
                eprintln!(
                    "  '{}' at {}:{} matches {} annotations:",
                    ambiguous.wip_ref.to_source_string(),
                    ambiguous.location.file_path.display(),
                    ambiguous.location.start_line,
                    ambiguous.candidates.len()
                );
                for candidate in &ambiguous.candidates {
                    eprintln!(
                        "    - {} ({}:{})",
                        candidate.node_ref.to_source_string(),
                        candidate.location.file_path.display(),
                        candidate.location.start_line
                    );
                }
                eprintln!();
            }
            return Ok(1);
        }
    }

    // Handle case with no updates
    if result.updates.is_empty() {
        if is_json {
            let output = build_wire_up_output(&[], &[], &[], WireUpStatus::Success);
            println!("{}", format_wire_up_json(&output));
        } else {
            println!("No WIP annotations or references found. Nothing to wire up.");
        }
        return Ok(0);
    }

    // Apply updates if not dry run
    if !dry_run {
        match apply_updates(result.updates.clone()) {
            Ok(_files_modified) => {
                // Updates applied successfully
            }
            Err(e) => {
                if is_json {
                    // For JSON, we'd need an IO error type, but for now just fail
                    eprintln!("Error writing files: {}", e);
                } else {
                    eprintln!("Error writing files: {}", e);
                }
                return Ok(1);
            }
        }
    }

    // Output results
    if is_json {
        let status = if dry_run {
            WireUpStatus::DryRun
        } else {
            WireUpStatus::Success
        };
        let output = build_wire_up_output(&result.updates, &[], &[], status);
        println!("{}", format_wire_up_json(&output));
    } else {
        // Text output
        let mut updates_by_file: HashMap<&PathBuf, Vec<&PendingUpdate>> = HashMap::new();
        for update in &result.updates {
            updates_by_file
                .entry(&update.file_path)
                .or_default()
                .push(update);
        }

        if dry_run {
            println!("Dry run - would make the following changes:\n");
        } else {
            println!("Making the following changes:\n");
        }

        for (file, file_updates) in &updates_by_file {
            println!("{}:", file.display());
            for update in file_updates {
                println!("  {} -> {}", update.old_value, update.new_value);
            }
            println!();
        }

        if dry_run {
            println!(
                "Run without --dry-run to apply {} update(s).",
                result.updates.len()
            );
        } else {
            let files_modified: std::collections::HashSet<_> =
                result.updates.iter().map(|u| &u.file_path).collect();
            println!(
                "Applied {} update(s) to {} file(s).",
                result.updates.len(),
                files_modified.len()
            );
        }
    }

    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::{
        Annotation, AttributeName, EdgeTypeName, IdAttribute, NodeType, SourceLocation,
        SpannedValue,
    };
    use crate::config::{Config, EdgeType};
    use std::collections::HashMap;
    use std::str::FromStr;

    fn make_config() -> Config {
        let mut edge_types = HashMap::new();
        edge_types.insert(
            EdgeTypeName::from_str("implements").unwrap(),
            EdgeType {
                attribute: AttributeName::from_str("requirements").unwrap(),
                from: NodeType::from_str("implementation").unwrap(),
                to: NodeType::from_str("requirement").unwrap(),
            },
        );

        Config {
            node_types: vec![
                NodeType::from_str("requirement").unwrap(),
                NodeType::from_str("implementation").unwrap(),
            ],
            edge_types,
            queries: HashMap::new(),
        }
    }

    fn make_annotation(
        id_attr: IdAttribute,
        id_span: SourceSpan,
        node_type: &str,
        attributes: HashMap<AttributeName, AttributeValue>,
    ) -> Annotation {
        Annotation {
            node_type: NodeType::from_str(node_type).unwrap(),
            id_spans: vec![SpannedValue::new(id_attr, id_span)],
            location: SourceLocation {
                file_path: PathBuf::from("test.md"),
                start_line: 1,
                start_column: 1,
                end_line: 1,
                end_column: 10,
            },
            attributes,
        }
    }

    fn make_wip_annotation(node_type: &str, description: Option<&str>) -> Annotation {
        let id_attr = IdAttribute::Wip {
            description: description.map(|s| s.to_string()),
        };
        make_annotation(id_attr, SourceSpan::new(0, 20), node_type, HashMap::new())
    }

    fn make_resolved_annotation(id: &str, node_type: &str) -> Annotation {
        let id_attr = IdAttribute::Resolved {
            description: None,
            id: AnnotationId::from_str(id).unwrap(),
        };
        make_annotation(id_attr, SourceSpan::new(0, 20), node_type, HashMap::new())
    }

    fn make_wip_ref(node_type: &str, description: Option<&str>) -> NodeReference {
        NodeReference::Wip {
            node_type: NodeType::from_str(node_type).unwrap(),
            description: description.map(|s| s.to_string()),
        }
    }

    fn make_ref_attr(refs: Vec<(NodeReference, SourceSpan)>) -> AttributeValue {
        AttributeValue::References(
            refs.into_iter()
                .map(|(r, span)| SpannedValue::new(r, span))
                .collect(),
        )
    }

    #[test]
    fn test_compute_wire_up_wip_annotation() {
        let config = make_config();
        let wip = make_wip_annotation("requirement", Some("User Login"));

        let graph = Graph::build(vec![wip], &config).unwrap();
        let result = compute_wire_up(&graph);

        assert!(result.errors.is_empty());
        assert_eq!(result.updates.len(), 1);

        let update = &result.updates[0];
        assert!(update.old_value.contains("wip"));
        assert!(!update.new_value.contains("wip"));
        // New value should be in format "description--<8 hex chars>"
        assert!(update.new_value.starts_with("User Login--"));
        // Verify 8 hex chars after separator
        let id_part = update.new_value.strip_prefix("User Login--").unwrap();
        assert_eq!(id_part.len(), 8);
        assert!(id_part.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_compute_wire_up_multiple_wip_annotations() {
        let config = make_config();
        let wip1 = make_wip_annotation("requirement", Some("Login"));
        let wip2 = make_wip_annotation("requirement", Some("Logout"));

        let graph = Graph::build(vec![wip1, wip2], &config).unwrap();
        let result = compute_wire_up(&graph);

        assert!(result.errors.is_empty());
        assert_eq!(result.updates.len(), 2);

        // Each should get a different ID
        assert_ne!(result.updates[0].new_value, result.updates[1].new_value);
    }

    #[test]
    fn test_compute_wire_up_wip_reference_to_resolved() {
        let config = make_config();

        // Create requirement with description "UserAuth" and id "abc12345"
        let req_id = IdAttribute::Resolved {
            description: Some("UserAuth".to_string()),
            id: AnnotationId::from_str("abc12345").unwrap(),
        };
        let req = make_annotation(req_id, SourceSpan::new(0, 30), "requirement", HashMap::new());

        // Create implementation with WIP reference that matches by description
        let wip_ref = make_wip_ref("requirement", Some("UserAuth"));
        let mut attrs = HashMap::new();
        attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![(wip_ref, SourceSpan::new(50, 70))]),
        );
        let impl_id = IdAttribute::Resolved {
            description: None,
            id: AnnotationId::from_str("impl0001").unwrap(),
        };
        let impl_ann = make_annotation(impl_id, SourceSpan::new(0, 20), "implementation", attrs);

        let graph = Graph::build(vec![req, impl_ann], &config).unwrap();
        let result = compute_wire_up(&graph);

        assert!(result.errors.is_empty());
        assert_eq!(result.updates.len(), 1);

        let update = &result.updates[0];
        // Old value is WIP format: "requirement-UserAuth--wip"
        assert!(update.old_value.contains("--wip"));
        // New value is resolved format: "requirement-UserAuth--abc12345"
        assert_eq!(update.new_value, "requirement-UserAuth--abc12345");
    }

    #[test]
    fn test_compute_wire_up_wip_reference_to_wip() {
        let config = make_config();
        let wip_req = make_wip_annotation("requirement", Some("User Auth"));

        // Create implementation with WIP reference to the WIP requirement
        let wip_ref = make_wip_ref("requirement", Some("User Auth"));
        let mut attrs = HashMap::new();
        attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![(wip_ref, SourceSpan::new(50, 70))]),
        );
        let impl_id = IdAttribute::Resolved {
            description: None,
            id: AnnotationId::from_str("impl0001").unwrap(),
        };
        let impl_ann = make_annotation(impl_id, SourceSpan::new(0, 20), "implementation", attrs);

        let graph = Graph::build(vec![wip_req, impl_ann], &config).unwrap();
        let result = compute_wire_up(&graph);

        assert!(result.errors.is_empty());
        // 2 updates: one for WIP annotation ID, one for WIP reference
        assert_eq!(result.updates.len(), 2);

        // Both updates contain "--wip" in old_value
        // - Annotation: "User Auth--wip" (IdAttribute format)
        // - Reference: "requirement-User Auth--wip" (NodeReference format)
        // Find by checking new_value format
        let ann_update = result
            .updates
            .iter()
            .find(|u| !u.new_value.contains("requirement"))
            .unwrap();
        let ref_update = result
            .updates
            .iter()
            .find(|u| u.new_value.contains("requirement"))
            .unwrap();

        // Extract the ID from the annotation update (format: "User Auth--<id>")
        let ann_id = ann_update.new_value.split("--").last().unwrap();
        // Reference update format is "requirement-User Auth--<id>"
        let ref_id = ref_update.new_value.split("--").last().unwrap();

        // Both should have the same generated ID
        assert_eq!(ann_id, ref_id);
    }

    #[test]
    fn test_compute_wire_up_no_match_error() {
        let config = make_config();

        // Create implementation with WIP reference to non-existent requirement
        let wip_ref = make_wip_ref("requirement", Some("NonExistent"));
        let mut attrs = HashMap::new();
        attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![(wip_ref, SourceSpan::new(50, 70))]),
        );
        let impl_id = IdAttribute::Resolved {
            description: None,
            id: AnnotationId::from_str("impl0001").unwrap(),
        };
        let impl_ann = make_annotation(impl_id, SourceSpan::new(0, 20), "implementation", attrs);

        let graph = Graph::build(vec![impl_ann], &config).unwrap();
        let result = compute_wire_up(&graph);

        assert_eq!(result.errors.len(), 1);
        assert!(matches!(&result.errors[0], WireUpError::NoMatch { .. }));
    }

    #[test]
    fn test_compute_wire_up_ambiguous_match_error() {
        let config = make_config();

        // Create two requirements with the same description (will match a WIP reference)
        let req1_id = IdAttribute::Resolved {
            description: Some("Login".to_string()),
            id: AnnotationId::from_str("abc12345").unwrap(),
        };
        let req1 = make_annotation(req1_id, SourceSpan::new(0, 20), "requirement", HashMap::new());

        let req2_id = IdAttribute::Resolved {
            description: Some("Login".to_string()),
            id: AnnotationId::from_str("def67890").unwrap(),
        };
        let req2 = make_annotation(req2_id, SourceSpan::new(0, 20), "requirement", HashMap::new());

        // Create implementation with WIP reference that matches both
        let wip_ref = make_wip_ref("requirement", Some("Login"));
        let mut attrs = HashMap::new();
        attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![(wip_ref, SourceSpan::new(50, 70))]),
        );
        let impl_id = IdAttribute::Resolved {
            description: None,
            id: AnnotationId::from_str("impl0001").unwrap(),
        };
        let impl_ann = make_annotation(impl_id, SourceSpan::new(0, 20), "implementation", attrs);

        let graph = Graph::build(vec![req1, req2, impl_ann], &config).unwrap();
        let result = compute_wire_up(&graph);

        // Ambiguous matches are now in the ambiguous field, not errors
        assert!(result.errors.is_empty());
        assert_eq!(result.ambiguous.len(), 1);
        assert_eq!(result.ambiguous[0].candidates.len(), 2);
    }

    #[test]
    fn test_compute_wire_up_no_wip_annotations() {
        let config = make_config();
        let req = make_resolved_annotation("abc12345", "requirement");
        let impl_ann = make_resolved_annotation("impl0001", "implementation");

        let graph = Graph::build(vec![req, impl_ann], &config).unwrap();
        let result = compute_wire_up(&graph);

        assert!(result.errors.is_empty());
        assert!(result.updates.is_empty());
    }

    #[test]
    fn test_wire_up_error_display() {
        let no_match = WireUpError::NoMatch {
            reference: "requirement:wip:Login".to_string(),
            file: PathBuf::from("test.md"),
            line: 42,
        };
        let display = format!("{}", no_match);
        assert!(display.contains("No annotation matches"));
        assert!(display.contains("test.md:42"));

        let ambiguous = WireUpError::AmbiguousMatch {
            reference: "requirement:wip:Login".to_string(),
            file: PathBuf::from("test.md"),
            line: 42,
            candidates: vec!["requirement:abc123".to_string(), "requirement:def456".to_string()],
        };
        let display = format!("{}", ambiguous);
        assert!(display.contains("Ambiguous"));
        assert!(display.contains("abc123"));
        assert!(display.contains("def456"));
    }

    #[test]
    fn test_apply_updates_single_file_single_update() {
        use tempfile::TempDir;

        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.md");

        // Create a file with content
        std::fs::write(&file_path, "Hello wip World").unwrap();

        let updates = vec![PendingUpdate {
            file_path: file_path.clone(),
            span: SourceSpan::new(6, 9), // "wip"
            old_value: "wip".to_string(),
            new_value: "abc12345".to_string(),
            update_type: UpdateType::AnnotationId,
            line: 1,
            column: 7,
        }];

        let result = apply_updates(updates).unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result.get(&file_path), Some(&1));

        let content = std::fs::read_to_string(&file_path).unwrap();
        assert_eq!(content, "Hello abc12345 World");
    }

    #[test]
    fn test_apply_updates_single_file_multiple_updates() {
        use tempfile::TempDir;

        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.md");

        // Create a file with multiple WIP markers
        std::fs::write(&file_path, "First wip and second wip here").unwrap();

        // Updates at different positions - order shouldn't matter since we sort
        let updates = vec![
            PendingUpdate {
                file_path: file_path.clone(),
                span: SourceSpan::new(6, 9), // First "wip"
                old_value: "wip".to_string(),
                new_value: "aaa11111".to_string(),
                update_type: UpdateType::AnnotationId,
                line: 1,
                column: 7,
            },
            PendingUpdate {
                file_path: file_path.clone(),
                span: SourceSpan::new(21, 24), // Second "wip"
                old_value: "wip".to_string(),
                new_value: "bbb22222".to_string(),
                update_type: UpdateType::AnnotationId,
                line: 1,
                column: 22,
            },
        ];

        let result = apply_updates(updates).unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result.get(&file_path), Some(&2));

        let content = std::fs::read_to_string(&file_path).unwrap();
        assert_eq!(content, "First aaa11111 and second bbb22222 here");
    }

    #[test]
    fn test_apply_updates_multiple_files() {
        use tempfile::TempDir;

        let temp_dir = TempDir::new().unwrap();
        let file1 = temp_dir.path().join("file1.md");
        let file2 = temp_dir.path().join("file2.ts");

        std::fs::write(&file1, "File one wip content").unwrap();
        std::fs::write(&file2, "File two wip content").unwrap();

        let updates = vec![
            PendingUpdate {
                file_path: file1.clone(),
                span: SourceSpan::new(9, 12),
                old_value: "wip".to_string(),
                new_value: "aaa11111".to_string(),
                update_type: UpdateType::AnnotationId,
                line: 1,
                column: 10,
            },
            PendingUpdate {
                file_path: file2.clone(),
                span: SourceSpan::new(9, 12),
                old_value: "wip".to_string(),
                new_value: "bbb22222".to_string(),
                update_type: UpdateType::AnnotationId,
                line: 1,
                column: 10,
            },
        ];

        let result = apply_updates(updates).unwrap();

        assert_eq!(result.len(), 2);
        assert_eq!(result.get(&file1), Some(&1));
        assert_eq!(result.get(&file2), Some(&1));

        assert_eq!(
            std::fs::read_to_string(&file1).unwrap(),
            "File one aaa11111 content"
        );
        assert_eq!(
            std::fs::read_to_string(&file2).unwrap(),
            "File two bbb22222 content"
        );
    }

    #[test]
    fn test_apply_updates_preserves_offsets_with_different_sized_replacements() {
        use tempfile::TempDir;

        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.md");

        // "wip" is 3 chars, replacement is 8 chars
        // This tests that applying from end to start preserves earlier offsets
        std::fs::write(&file_path, "A wip B wip C").unwrap();

        let updates = vec![
            PendingUpdate {
                file_path: file_path.clone(),
                span: SourceSpan::new(2, 5), // First "wip"
                old_value: "wip".to_string(),
                new_value: "12345678".to_string(),
                update_type: UpdateType::AnnotationId,
                line: 1,
                column: 3,
            },
            PendingUpdate {
                file_path: file_path.clone(),
                span: SourceSpan::new(8, 11), // Second "wip"
                old_value: "wip".to_string(),
                new_value: "abcdefgh".to_string(),
                update_type: UpdateType::AnnotationId,
                line: 1,
                column: 9,
            },
        ];

        let result = apply_updates(updates).unwrap();
        assert_eq!(result.get(&file_path), Some(&2));

        let content = std::fs::read_to_string(&file_path).unwrap();
        assert_eq!(content, "A 12345678 B abcdefgh C");
    }

    #[test]
    fn test_apply_updates_empty_list() {
        let result = apply_updates(vec![]).unwrap();
        assert!(result.is_empty());
    }
}
