//! Diff command implementation for showing changes to annotations between commits.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::annotation::{Annotation, NodeReference};
use crate::cli::{CliGroupMode, OutputFormat};
use crate::config::Config;
use crate::filter::evaluate_path;
use crate::git;
use crate::git::diff_parser::{parse_unified_diff, DiffHunk, FileDiff};
use crate::graph::Graph;
use crate::project::scan_all_files;
use crate::query::GroupMode;

/// Represents a code change associated with a matched node.
#[derive(Debug)]
struct NodeChange<'a> {
    annotation: &'a Annotation,
    hunks: Vec<DiffHunk>,
}

/// Represents a group of changes keyed by a group node.
#[derive(Debug)]
struct GroupedChanges<'a> {
    /// The group key annotation (None for ungrouped/orphaned changes)
    key: Option<&'a Annotation>,
    /// Changes to nodes in this group
    changes: Vec<NodeChange<'a>>,
}

/// Result of mapping diff hunks to query-matched nodes.
#[derive(Debug)]
struct DiffMapping<'a> {
    query_name: String,
    from_label: String,
    to_label: String,
    /// Grouped changes (or flat if no group_by)
    groups: Vec<GroupedChanges<'a>>,
    /// Orphaned hunks not matching any query node
    orphaned: Vec<OrphanedChange>,
}

/// A change in a file that doesn't match any query node.
#[derive(Debug)]
struct OrphanedChange {
    file_path: String,
    hunks: Vec<DiffHunk>,
}

pub fn run_diff_command(
    root: &Path,
    config: &Config,
    query_name: &str,
    from: Option<&str>,
    to: Option<&str>,
    format: OutputFormat,
    group_mode: CliGroupMode,
) -> anyhow::Result<i32> {
    // Look up query
    let query = config.queries.get(query_name).ok_or_else(|| {
        let available = config
            .queries
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        anyhow::anyhow!(
            "Query '{}' not found. Available queries: {}",
            query_name,
            available
        )
    })?;

    // Determine endpoints based on --from and --to flags
    // Neither: HEAD to working tree
    // Only --from: from-commit to working tree
    // Only --to: HEAD to to-commit
    // Both: from-commit to to-commit
    let from_commit = from.unwrap_or("HEAD");

    let from_label = from_commit.to_string();
    let to_label = to
        .map(|s| s.to_string())
        .unwrap_or_else(|| "working tree".to_string());

    // Build "from" graph (always from a commit)
    let from_temp = git::extract_commit_to_temp(from_commit, root)?;
    let from_root = from_temp.path();
    let from_annotations = scan_all_files(from_root, config)?;
    let _from_graph = Graph::build(from_annotations, config)?;

    // Build "to" graph (either from a commit or working tree)
    let to_temp;
    let to_root = if let Some(to_commit) = to {
        to_temp = git::extract_commit_to_temp(to_commit, root)?;
        to_temp.path()
    } else {
        root
    };
    let to_annotations = scan_all_files(to_root, config)?;
    let to_graph = Graph::build(to_annotations, config)?;

    // Get matched nodes from "to" graph (we show changes TO these nodes)
    let matched_annotations: Vec<&Annotation> = to_graph
        .all_annotations()
        .into_iter()
        .filter(|ann| query.filter.matches(ann, &to_graph))
        .collect();

    // Get unified diff between endpoints
    let unified_diff = git::get_unified_diff(from_commit, to, root)?;
    let file_diffs = parse_unified_diff(&unified_diff)?;

    // Map hunks to matched nodes
    let mapping = map_hunks_to_nodes(
        query_name,
        &from_label,
        &to_label,
        &matched_annotations,
        &file_diffs,
        query.group_by.as_deref(),
        &to_graph,
        group_mode.into(),
        to_root,
    );

    // Output
    match format {
        OutputFormat::Text => {
            print_text_output(&mapping);
            // Return 1 if there are changes, 0 otherwise
            let has_changes = !mapping.groups.is_empty() || !mapping.orphaned.is_empty();
            if has_changes {
                Ok(1)
            } else {
                Ok(0)
            }
        }
        OutputFormat::Json => {
            let json = to_json_output(&mapping);
            println!("{}", serde_json::to_string_pretty(&json)?);
            Ok(0)
        }
    }
}

/// Map diff hunks to query-matched nodes, optionally grouping by a path.
fn map_hunks_to_nodes<'a>(
    query_name: &str,
    from_label: &str,
    to_label: &str,
    matched: &[&'a Annotation],
    file_diffs: &[FileDiff],
    group_by: Option<&str>,
    graph: &'a Graph,
    group_mode: GroupMode,
    to_root: &Path,
) -> DiffMapping<'a> {
    // Build a map of file path -> annotations for quick lookup
    // We use the relative path (strip the to_root prefix) for matching with diff paths
    let mut file_to_annotations: HashMap<PathBuf, Vec<&'a Annotation>> = HashMap::new();
    for ann in matched {
        // Get relative path by stripping to_root prefix
        let rel_path = ann
            .location
            .file_path
            .strip_prefix(to_root)
            .unwrap_or(&ann.location.file_path)
            .to_path_buf();
        file_to_annotations.entry(rel_path).or_default().push(ann);
    }

    // Collect changes per annotation (keyed by NodeReference for graph lookup)
    let mut annotation_hunks: HashMap<NodeReference, Vec<DiffHunk>> = HashMap::new();
    let mut orphaned: Vec<OrphanedChange> = Vec::new();

    for file_diff in file_diffs {
        let file_path = &file_diff.new_path;

        if let Some(annotations) = file_to_annotations.get(file_path) {
            // Check each hunk against each annotation's range
            let mut unmatched_hunks: Vec<DiffHunk> = Vec::new();

            for hunk in &file_diff.hunks {
                let hunk_start = hunk.new_start;
                let hunk_end = hunk.new_start + hunk.new_count;

                let mut matched_any = false;
                for ann in annotations {
                    // Check if hunk overlaps with annotation's source range
                    let ann_start = ann.location.start_line;
                    let ann_end = ann.location.end_line;

                    if ranges_overlap(hunk_start, hunk_end, ann_start, ann_end) {
                        annotation_hunks
                            .entry(ann.node_reference())
                            .or_default()
                            .push(hunk.clone());
                        matched_any = true;
                    }
                }

                if !matched_any {
                    unmatched_hunks.push(hunk.clone());
                }
            }

            if !unmatched_hunks.is_empty() {
                orphaned.push(OrphanedChange {
                    file_path: file_diff.new_path.display().to_string(),
                    hunks: unmatched_hunks,
                });
            }
        } else {
            // No matched annotations in this file - all hunks are orphaned
            if !file_diff.hunks.is_empty() {
                orphaned.push(OrphanedChange {
                    file_path: file_diff.new_path.display().to_string(),
                    hunks: file_diff.hunks.clone(),
                });
            }
        }
    }

    // Build NodeChange list from annotations that have hunks
    let node_changes: Vec<NodeChange<'a>> = matched
        .iter()
        .filter_map(|ann| {
            annotation_hunks
                .get(&ann.node_reference())
                .map(|hunks| NodeChange {
                    annotation: ann,
                    hunks: hunks.clone(),
                })
        })
        .collect();

    // Group the changes if group_by is specified
    let groups = if let Some(group_by_path) = group_by {
        group_changes(&node_changes, group_by_path, graph, group_mode)
    } else {
        // No grouping - single flat group with no key
        if node_changes.is_empty() {
            vec![]
        } else {
            vec![GroupedChanges {
                key: None,
                changes: node_changes,
            }]
        }
    };

    DiffMapping {
        query_name: query_name.to_string(),
        from_label: from_label.to_string(),
        to_label: to_label.to_string(),
        groups,
        orphaned,
    }
}

/// Check if two ranges overlap.
fn ranges_overlap(start1: usize, end1: usize, start2: usize, end2: usize) -> bool {
    start1 < end2 && start2 < end1
}

/// Group node changes by evaluating the group_by path.
fn group_changes<'a>(
    changes: &[NodeChange<'a>],
    group_by_path: &str,
    graph: &'a Graph,
    mode: GroupMode,
) -> Vec<GroupedChanges<'a>> {
    use crate::filter::parse_path;

    let path = match parse_path(group_by_path) {
        Ok(p) => p,
        Err(_) => {
            // If path parsing fails, return flat list
            return vec![GroupedChanges {
                key: None,
                changes: changes.to_vec(),
            }];
        }
    };

    let mut groups: HashMap<NodeReference, Vec<NodeChange<'a>>> = HashMap::new();
    let mut ungrouped: Vec<NodeChange<'a>> = Vec::new();
    let mut assigned: std::collections::HashSet<NodeReference> = std::collections::HashSet::new();

    for change in changes {
        let group_keys = evaluate_path(&path, change.annotation, graph);

        if group_keys.is_empty() {
            ungrouped.push(change.clone());
        } else {
            match mode {
                GroupMode::Unique => {
                    if !assigned.contains(&change.annotation.node_reference()) {
                        let key_ref = group_keys[0].node_reference();
                        groups
                            .entry(key_ref.clone())
                            .or_default()
                            .push(change.clone());
                        assigned.insert(change.annotation.node_reference());
                    }
                }
                GroupMode::Duplicate => {
                    for key in &group_keys {
                        groups
                            .entry(key.node_reference())
                            .or_default()
                            .push(change.clone());
                    }
                }
            }
        }
    }

    // Convert to GroupedChanges
    let mut result: Vec<GroupedChanges<'a>> = groups
        .into_iter()
        .filter_map(|(key_ref, changes)| {
            let anns = graph.get_by_reference(&key_ref);
            anns.first().map(|key_ann| GroupedChanges {
                key: Some(*key_ann),
                changes,
            })
        })
        .collect();

    // Sort by key for consistent output
    result.sort_by(|a, b| {
        let a_ref = a.key.map(|k| k.node_reference().to_source_string());
        let b_ref = b.key.map(|k| k.node_reference().to_source_string());
        a_ref.cmp(&b_ref)
    });

    // Add ungrouped at the end
    if !ungrouped.is_empty() {
        result.push(GroupedChanges {
            key: None,
            changes: ungrouped,
        });
    }

    result
}

impl<'a> Clone for NodeChange<'a> {
    fn clone(&self) -> Self {
        NodeChange {
            annotation: self.annotation,
            hunks: self.hunks.clone(),
        }
    }
}

// ============================================================================
// Text Output
// ============================================================================

fn print_text_output(mapping: &DiffMapping) {
    println!(
        "Diff: {} ({} → {})\n",
        mapping.query_name, mapping.from_label, mapping.to_label
    );

    if mapping.groups.is_empty() && mapping.orphaned.is_empty() {
        println!("No changes.");
        return;
    }

    for group in &mapping.groups {
        // Print group header
        if let Some(key) = group.key {
            println!("## {} ({})", key.id(), key.node_type);
        }

        // Print changes in this group
        for change in &group.changes {
            println!(
                "\n  {} at {}",
                change.annotation.id(),
                change.annotation.location.display()
            );
            for hunk in &change.hunks {
                let added = hunk.lines.iter().filter(|l| l.starts_with('+')).count();
                let removed = hunk.lines.iter().filter(|l| l.starts_with('-')).count();
                println!(
                    "  @@ -{},{} +{},{} @@ (+{} -{})",
                    hunk.old_start, hunk.old_count, hunk.new_start, hunk.new_count, added, removed
                );
                for line in &hunk.lines {
                    println!("  {}", line);
                }
            }
        }

        if group.key.is_some() {
            println!();
        }
    }

    // Print orphaned changes
    if !mapping.orphaned.is_empty() {
        println!("\n## Orphaned Changes");
        for orphaned in &mapping.orphaned {
            println!("\n  {}", orphaned.file_path);
            for hunk in &orphaned.hunks {
                let added = hunk.lines.iter().filter(|l| l.starts_with('+')).count();
                let removed = hunk.lines.iter().filter(|l| l.starts_with('-')).count();
                println!(
                    "  @@ -{},{} +{},{} @@ (+{} -{})",
                    hunk.old_start, hunk.old_count, hunk.new_start, hunk.new_count, added, removed
                );
            }
        }
    }

    // Summary
    let total_changes: usize = mapping.groups.iter().map(|g| g.changes.len()).sum();
    println!(
        "\nTotal: {} changed node(s) in {} group(s), {} orphaned file(s)",
        total_changes,
        mapping.groups.len(),
        mapping.orphaned.len()
    );
}

// ============================================================================
// JSON Output
// ============================================================================

#[derive(Debug, Serialize)]
struct DiffJsonOutput {
    query: String,
    from: String,
    to: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    groups: Option<Vec<GroupJson>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    changes: Option<Vec<ChangeJson>>,
    orphaned: Vec<OrphanedJson>,
}

#[derive(Debug, Serialize)]
struct GroupJson {
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<NodeJson>,
    changes: Vec<ChangeJson>,
}

#[derive(Debug, Serialize)]
struct ChangeJson {
    id: String,
    #[serde(rename = "type")]
    node_type: String,
    file: String,
    line: usize,
    hunks: Vec<HunkJson>,
}

#[derive(Debug, Serialize)]
struct NodeJson {
    id: String,
    #[serde(rename = "type")]
    node_type: String,
    file: String,
    line: usize,
}

#[derive(Debug, Serialize)]
struct HunkJson {
    old_start: usize,
    old_count: usize,
    new_start: usize,
    new_count: usize,
    lines: Vec<String>,
}

#[derive(Debug, Serialize)]
struct OrphanedJson {
    file: String,
    hunks: Vec<HunkJson>,
}

fn to_json_output(mapping: &DiffMapping) -> DiffJsonOutput {
    let has_grouping = mapping.groups.iter().any(|g| g.key.is_some());

    let (groups, changes) = if has_grouping {
        // Grouped output
        let groups: Vec<GroupJson> = mapping
            .groups
            .iter()
            .map(|g| GroupJson {
                key: g.key.map(|k| NodeJson {
                    id: k.id().to_string(),
                    node_type: k.node_type.to_string(),
                    file: k.location.file_path.display().to_string(),
                    line: k.location.start_line,
                }),
                changes: g.changes.iter().map(node_change_to_json).collect(),
            })
            .collect();
        (Some(groups), None)
    } else {
        // Flat output
        let changes: Vec<ChangeJson> = mapping
            .groups
            .iter()
            .flat_map(|g| g.changes.iter().map(node_change_to_json))
            .collect();
        (None, Some(changes))
    };

    let orphaned: Vec<OrphanedJson> = mapping
        .orphaned
        .iter()
        .map(|o| OrphanedJson {
            file: o.file_path.clone(),
            hunks: o.hunks.iter().map(hunk_to_json).collect(),
        })
        .collect();

    DiffJsonOutput {
        query: mapping.query_name.clone(),
        from: mapping.from_label.clone(),
        to: mapping.to_label.clone(),
        groups,
        changes,
        orphaned,
    }
}

fn node_change_to_json(change: &NodeChange) -> ChangeJson {
    ChangeJson {
        id: change.annotation.id().to_string(),
        node_type: change.annotation.node_type.to_string(),
        file: change.annotation.location.file_path.display().to_string(),
        line: change.annotation.location.start_line,
        hunks: change.hunks.iter().map(hunk_to_json).collect(),
    }
}

fn hunk_to_json(hunk: &DiffHunk) -> HunkJson {
    HunkJson {
        old_start: hunk.old_start,
        old_count: hunk.old_count,
        new_start: hunk.new_start,
        new_count: hunk.new_count,
        lines: hunk.lines.clone(),
    }
}
