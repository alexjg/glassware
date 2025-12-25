use std::collections::HashMap;
use std::path::PathBuf;

use crate::annotation::{Annotation, AnnotationId};
use crate::git::diff_parser::{DiffHunk, FileDiff};
use crate::graph::Graph;

/// Maps code changes to requirements.
#[derive(Debug)]
pub struct ChangeMapping {
    /// Requirements that have associated code changes
    pub requirement_changes: HashMap<AnnotationId, RequirementChanges>,
    /// Code changes not linked to any requirement
    pub orphaned_changes: Vec<OrphanedChange>,
}

/// Code changes for a specific requirement.
#[derive(Debug)]
pub struct RequirementChanges {
    /// The requirement annotation
    pub requirement: Annotation,
    /// Implementations affected by code changes
    pub implementations: Vec<ImplementationChange>,
}

/// Code changes for a specific implementation.
#[derive(Debug)]
pub struct ImplementationChange {
    /// The implementation annotation
    pub implementation: Annotation,
    /// Diff hunks that overlap this implementation
    pub hunks: Vec<DiffHunk>,
}

/// Code changes not linked to any requirement.
#[derive(Debug)]
pub struct OrphanedChange {
    /// Path to the file with orphaned changes
    pub file_path: PathBuf,
    /// Diff hunks not overlapping any implementation
    pub hunks: Vec<DiffHunk>,
}

/// Check if a hunk overlaps with any requirement annotations.
///
/// Requirement changes are already tracked separately in the requirement diff,
/// so we exclude them from code change tracking to avoid duplication.
fn overlaps_with_requirements(
    graph: &Graph,
    file_path: &PathBuf,
    hunk: &DiffHunk,
) -> bool {
    for req_ann in graph.requirements() {
        let req_path = &req_ann.location.file_path;

        // Check if file paths match
        if req_path == file_path || req_path.ends_with(file_path) || file_path.ends_with(req_path) {
            // Get the line range to check
            let (check_start, check_end) = if hunk.lines.is_empty() {
                (hunk.new_start, hunk.new_start + hunk.new_count.saturating_sub(1))
            } else if let Some((changed_start, changed_end)) = hunk.changed_line_range() {
                (changed_start, changed_end)
            } else {
                continue;
            };

            let req_start = req_ann.location.start_line;
            let req_end = req_ann.location.end_line;

            if check_start <= req_end && check_end >= req_start {
                return true;
            }
        }
    }
    false
}

/// Map code changes to requirements.
///
/// For each hunk, finds implementations that overlap the changed line range,
/// then traces implementations to their requirements.
pub fn map_changes_to_requirements(
    graph: &Graph,
    file_diffs: Vec<FileDiff>,
) -> ChangeMapping {
    let mut requirement_map: HashMap<AnnotationId, RequirementChanges> = HashMap::new();
    let mut orphaned_changes = Vec::new();

    for file_diff in file_diffs {
        // Group orphaned hunks by file
        let mut file_orphaned_hunks = Vec::new();

        for hunk in file_diff.hunks {
            // Skip hunks that overlap with requirement annotations, since requirement
            // changes are already tracked separately in the requirement diff
            if overlaps_with_requirements(graph, &file_diff.new_path, &hunk) {
                continue;
            }

            // Find implementations that overlap this hunk
            let overlapping_impls = find_overlapping_implementations(graph, &file_diff.new_path, &hunk);

            if overlapping_impls.is_empty() {
                // No implementation found - this is orphaned
                file_orphaned_hunks.push(hunk);
            } else {
                // Process each overlapping implementation
                for impl_ann in overlapping_impls {
                    // Get the requirements this implementation satisfies
                    let req_ids = &impl_ann.requirements;

                    for req_id in req_ids {
                        // Get the requirement annotation
                        if let Some(req_ann) = graph.get_annotation(req_id) {
                            // Add this hunk to the requirement's changes
                            let req_changes = requirement_map.entry(req_id.clone()).or_insert_with(|| {
                                RequirementChanges {
                                    requirement: req_ann.clone(),
                                    implementations: Vec::new(),
                                }
                            });

                            // Find or create the implementation entry
                            if let Some(impl_change) = req_changes
                                .implementations
                                .iter_mut()
                                .find(|ic| ic.implementation.id == impl_ann.id)
                            {
                                // Add hunk to existing implementation
                                impl_change.hunks.push(hunk.clone());
                            } else {
                                // Create new implementation entry
                                req_changes.implementations.push(ImplementationChange {
                                    implementation: impl_ann.clone(),
                                    hunks: vec![hunk.clone()],
                                });
                            }
                        }
                    }
                }
            }
        }

        // Add orphaned changes for this file if any
        if !file_orphaned_hunks.is_empty() {
            orphaned_changes.push(OrphanedChange {
                file_path: file_diff.new_path.clone(),
                hunks: file_orphaned_hunks,
            });
        }
    }

    ChangeMapping {
        requirement_changes: requirement_map,
        orphaned_changes,
    }
}

/// Find implementations that overlap with a given hunk.
///
/// A hunk overlaps an implementation if:
/// hunk.new_start <= impl.end_line && hunk.new_start + hunk.new_count >= impl.start_line
fn find_overlapping_implementations<'a>(
    graph: &'a Graph,
    file_path: &PathBuf,
    hunk: &DiffHunk,
) -> Vec<&'a Annotation> {
    let mut overlapping = Vec::new();

    // Get all implementations in the graph
    for impl_ann in graph.implementations() {
        // Check if the file path matches
        // Compare as relative paths to handle different root directories
        let impl_path = &impl_ann.location.file_path;

        // Simple path comparison - could be made more sophisticated
        if impl_path == file_path || impl_path.ends_with(file_path) || file_path.ends_with(impl_path) {
            // Get the line range to check for overlap
            // If the hunk has actual diff lines, use only the changed lines (not context)
            // Otherwise (e.g., in tests or pure deletions), use the full hunk range
            let (check_start, check_end) = if hunk.lines.is_empty() {
                // No diff lines (e.g., test hunk) - use full hunk range
                (hunk.new_start, hunk.new_start + hunk.new_count.saturating_sub(1))
            } else if let Some((changed_start, changed_end)) = hunk.changed_line_range() {
                // Has diff lines with changes - use only changed lines
                (changed_start, changed_end)
            } else {
                // Has diff lines but no additions (only deletions/context) - skip
                continue;
            };

            let impl_start = impl_ann.location.start_line;
            let impl_end = impl_ann.location.end_line;

            if check_start <= impl_end && check_end >= impl_start {
                overlapping.push(impl_ann);
            }
        }
    }

    overlapping
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::SourceLocation;
    use std::collections::HashMap;

    fn make_implementation(
        id: &str,
        file: &str,
        start_line: usize,
        end_line: usize,
        requirements: Vec<&str>,
    ) -> Annotation {
        let mut attributes = HashMap::new();
        let req_ids: Vec<AnnotationId> = requirements.iter()
            .map(|s| s.parse().unwrap())
            .collect();
        attributes.insert(
            "requirements".to_string(),
            requirements.into_iter().map(|s| s.to_string()).collect(),
        );

        Annotation {
            id: id.parse().unwrap(),
            node_type: "implementation".parse().unwrap(),
            location: SourceLocation {
                file_path: PathBuf::from(file),
                start_line,
                end_line,
                start_column: 0,
                end_column: 0,
            },
            attributes,
            requirements: req_ids,
        }
    }

    fn make_requirement(id: &str, file: &str, line: usize) -> Annotation {
        Annotation {
            id: id.parse().unwrap(),
            node_type: "requirement".parse().unwrap(),
            location: SourceLocation {
                file_path: PathBuf::from(file),
                start_line: line,
                end_line: line,
                start_column: 0,
                end_column: 0,
            },
            attributes: HashMap::new(),
            requirements: Vec::new(),
        }
    }

    fn make_hunk(new_start: usize, new_count: usize) -> DiffHunk {
        DiffHunk {
            old_start: new_start,
            old_count: new_count,
            new_start,
            new_count,
            header: String::new(),
            lines: Vec::new(),
        }
    }

    #[test]
    fn test_simple_overlap() {
        let req1 = make_requirement("req-1", "design/test.md", 1);
        let impl1 = make_implementation("impl-1", "src/test.rs", 10, 20, vec!["req-1"]);

        let graph = Graph::build(vec![req1, impl1]).unwrap();

        let file_diff = FileDiff {
            old_path: PathBuf::from("src/test.rs"),
            new_path: PathBuf::from("src/test.rs"),
            hunks: vec![make_hunk(15, 3)], // Overlaps lines 15-18
        };

        let mapping = map_changes_to_requirements(&graph, vec![file_diff]);

        assert_eq!(mapping.requirement_changes.len(), 1);
        assert_eq!(mapping.orphaned_changes.len(), 0);

        let req_id: AnnotationId = "req-1".parse().unwrap();
        let req_changes = mapping.requirement_changes.get(&req_id).unwrap();
        assert_eq!(req_changes.implementations.len(), 1);
        assert_eq!(req_changes.implementations[0].hunks.len(), 1);
    }

    #[test]
    fn test_no_overlap() {
        let req1 = make_requirement("req-1", "design/test.md", 1);
        let impl1 = make_implementation("impl-1", "src/test.rs", 10, 20, vec!["req-1"]);

        let graph = Graph::build(vec![req1, impl1]).unwrap();

        let file_diff = FileDiff {
            old_path: PathBuf::from("src/test.rs"),
            new_path: PathBuf::from("src/test.rs"),
            hunks: vec![make_hunk(50, 3)], // Does not overlap lines 10-20
        };

        let mapping = map_changes_to_requirements(&graph, vec![file_diff]);

        assert_eq!(mapping.requirement_changes.len(), 0);
        assert_eq!(mapping.orphaned_changes.len(), 1);
        assert_eq!(mapping.orphaned_changes[0].hunks.len(), 1);
    }

    #[test]
    fn test_multiple_implementations_one_requirement() {
        let req1 = make_requirement("req-1", "design/test.md", 1);
        let impl1 = make_implementation("impl-1", "src/test.rs", 10, 20, vec!["req-1"]);
        let impl2 = make_implementation("impl-2", "src/test.rs", 30, 40, vec!["req-1"]);

        let graph = Graph::build(vec![req1, impl1, impl2]).unwrap();

        let file_diff = FileDiff {
            old_path: PathBuf::from("src/test.rs"),
            new_path: PathBuf::from("src/test.rs"),
            hunks: vec![
                make_hunk(15, 3), // Overlaps impl-1
                make_hunk(35, 2), // Overlaps impl-2
            ],
        };

        let mapping = map_changes_to_requirements(&graph, vec![file_diff]);

        assert_eq!(mapping.requirement_changes.len(), 1);
        let req_id: AnnotationId = "req-1".parse().unwrap();
        let req_changes = mapping.requirement_changes.get(&req_id).unwrap();
        assert_eq!(req_changes.implementations.len(), 2);
    }

    #[test]
    fn test_one_implementation_multiple_requirements() {
        let req1 = make_requirement("req-1", "design/test.md", 1);
        let req2 = make_requirement("req-2", "design/test.md", 2);
        let impl1 = make_implementation("impl-1", "src/test.rs", 10, 20, vec!["req-1", "req-2"]);

        let graph = Graph::build(vec![req1, req2, impl1]).unwrap();

        let file_diff = FileDiff {
            old_path: PathBuf::from("src/test.rs"),
            new_path: PathBuf::from("src/test.rs"),
            hunks: vec![make_hunk(15, 3)], // Overlaps impl-1
        };

        let mapping = map_changes_to_requirements(&graph, vec![file_diff]);

        assert_eq!(mapping.requirement_changes.len(), 2);

        let req1_id: AnnotationId = "req-1".parse().unwrap();
        let req2_id: AnnotationId = "req-2".parse().unwrap();
        assert!(mapping.requirement_changes.contains_key(&req1_id));
        assert!(mapping.requirement_changes.contains_key(&req2_id));
    }
}
