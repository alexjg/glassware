use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::annotation::{Annotation, AnnotationId};
use crate::git::diff_parser::DiffHunk;
use crate::graph::change_mapping::ChangeMapping;
use crate::graph::Graph;

/// Represents the differences between two graphs of requirements.
#[derive(Debug)]
pub struct GraphDiff {
    /// Requirements that exist in the new graph but not in the old graph.
    pub new_requirements: Vec<Annotation>,
    /// Requirements that exist in the old graph but not in the new graph.
    pub deleted_requirements: Vec<Annotation>,
    /// Requirements that exist in both graphs but have changed.
    /// Tuple of (old_annotation, new_annotation).
    pub changed_requirements: Vec<(Annotation, Annotation)>,
    /// Requirements that exist in both graphs and are unchanged.
    pub unchanged_requirements: Vec<Annotation>,
}

impl GraphDiff {
    /// Returns true if there are any changes between the two graphs.
    pub fn has_changes(&self) -> bool {
        !self.new_requirements.is_empty()
            || !self.deleted_requirements.is_empty()
            || !self.changed_requirements.is_empty()
    }

    /// Returns the total number of requirements in the new graph.
    pub fn total_count(&self) -> usize {
        self.new_requirements.len()
            + self.changed_requirements.len()
            + self.unchanged_requirements.len()
    }

    /// Convert to a JSON-serializable format
    pub fn to_json(&self, from: &str, to: &str) -> DiffJson {
        DiffJson {
            comparing: ComparingJson {
                from: from.to_string(),
                to: to.to_string(),
            },
            new_requirements: self.new_requirements.clone(),
            deleted_requirements: self.deleted_requirements.clone(),
            changed_requirements: self.changed_requirements.iter().map(|(old, new)| {
                ChangedRequirementJson {
                    old: old.clone(),
                    new: new.clone(),
                }
            }).collect(),
            unchanged_requirements: self.unchanged_requirements.clone(),
            summary: SummaryJson {
                new_count: self.new_requirements.len(),
                deleted_count: self.deleted_requirements.len(),
                changed_count: self.changed_requirements.len(),
                unchanged_count: self.unchanged_requirements.len(),
            },
            code_changes: None,
        }
    }
}

/// JSON-serializable representation of comparing metadata
#[derive(Debug, Serialize)]
pub(crate) struct ComparingJson {
    pub from: String,
    pub to: String,
}

/// JSON-serializable representation of a changed requirement
#[derive(Debug, Serialize)]
pub(crate) struct ChangedRequirementJson {
    pub old: Annotation,
    pub new: Annotation,
}

/// JSON-serializable representation of diff summary
#[derive(Debug, Serialize)]
pub(crate) struct SummaryJson {
    pub new_count: usize,
    pub deleted_count: usize,
    pub changed_count: usize,
    pub unchanged_count: usize,
}

/// JSON-serializable representation of a diff hunk
#[derive(Debug, Serialize, Clone)]
pub(crate) struct DiffHunkJson {
    pub old_start: usize,
    pub old_count: usize,
    pub new_start: usize,
    pub new_count: usize,
    pub header: String,
    pub lines: Vec<String>,
}

/// JSON-serializable representation of an implementation with code changes
#[derive(Debug, Serialize)]
pub(crate) struct ImplementationChangeJson {
    pub implementation: Annotation,
    pub hunks: Vec<DiffHunkJson>,
}

/// JSON-serializable representation of a requirement with code changes
#[derive(Debug, Serialize)]
pub(crate) struct RequirementChangesJson {
    pub requirement: Annotation,
    pub implementations: Vec<ImplementationChangeJson>,
}

/// JSON-serializable representation of orphaned code changes
#[derive(Debug, Serialize)]
pub(crate) struct OrphanedChangeJson {
    pub file_path: String,
    pub hunks: Vec<DiffHunkJson>,
}

/// JSON-serializable representation of code changes
#[derive(Debug, Serialize)]
pub(crate) struct CodeChangesJson {
    pub requirement_changes: Vec<RequirementChangesJson>,
    pub orphaned_changes: Vec<OrphanedChangeJson>,
}

/// JSON-serializable representation of the entire diff
#[derive(Debug, Serialize)]
pub(crate) struct DiffJson {
    pub comparing: ComparingJson,
    pub new_requirements: Vec<Annotation>,
    pub deleted_requirements: Vec<Annotation>,
    pub changed_requirements: Vec<ChangedRequirementJson>,
    pub unchanged_requirements: Vec<Annotation>,
    pub summary: SummaryJson,
    pub code_changes: Option<CodeChangesJson>,
}

/// Compute the differences between two graphs.
///
/// Compares requirements by ID and detects new, deleted, and changed requirements.
/// File paths are compared as relative paths from their respective roots.
pub fn compute_diff(old_graph: &Graph, new_graph: &Graph, old_root: &std::path::Path, new_root: &std::path::Path) -> GraphDiff {
    let old_requirements: HashMap<&AnnotationId, &Annotation> = old_graph
        .requirements()
        .into_iter()
        .map(|ann| (&ann.id, ann))
        .collect();

    let new_requirements: HashMap<&AnnotationId, &Annotation> = new_graph
        .requirements()
        .into_iter()
        .map(|ann| (&ann.id, ann))
        .collect();

    let old_ids: HashSet<&AnnotationId> = old_requirements.keys().copied().collect();
    let new_ids: HashSet<&AnnotationId> = new_requirements.keys().copied().collect();

    // New requirements: in new but not in old
    let new_req_ids: Vec<&AnnotationId> = new_ids.difference(&old_ids).copied().collect();
    let mut new_requirements_vec: Vec<Annotation> = new_req_ids
        .iter()
        .map(|id| new_requirements[id].clone())
        .collect();
    new_requirements_vec.sort_by(|a, b| a.id.cmp(&b.id));

    // Deleted requirements: in old but not in new
    let deleted_req_ids: Vec<&AnnotationId> = old_ids.difference(&new_ids).copied().collect();
    let mut deleted_requirements_vec: Vec<Annotation> = deleted_req_ids
        .iter()
        .map(|id| old_requirements[id].clone())
        .collect();
    deleted_requirements_vec.sort_by(|a, b| a.id.cmp(&b.id));

    // Check for changes in requirements that exist in both
    let common_ids: Vec<&AnnotationId> = old_ids.intersection(&new_ids).copied().collect();
    let mut changed_requirements_vec = Vec::new();
    let mut unchanged_requirements_vec = Vec::new();

    for id in common_ids {
        let old_ann = old_requirements[id];
        let new_ann = new_requirements[id];

        if annotations_differ(old_ann, new_ann, old_root, new_root) {
            changed_requirements_vec.push((old_ann.clone(), new_ann.clone()));
        } else {
            unchanged_requirements_vec.push(new_ann.clone());
        }
    }

    changed_requirements_vec.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    unchanged_requirements_vec.sort_by(|a, b| a.id.cmp(&b.id));

    GraphDiff {
        new_requirements: new_requirements_vec,
        deleted_requirements: deleted_requirements_vec,
        changed_requirements: changed_requirements_vec,
        unchanged_requirements: unchanged_requirements_vec,
    }
}

/// Convert a ChangeMapping to JSON-serializable format.
pub fn change_mapping_to_json(change_mapping: &ChangeMapping) -> CodeChangesJson {
    // Convert DiffHunk to DiffHunkJson
    fn hunk_to_json(hunk: &DiffHunk) -> DiffHunkJson {
        DiffHunkJson {
            old_start: hunk.old_start,
            old_count: hunk.old_count,
            new_start: hunk.new_start,
            new_count: hunk.new_count,
            header: hunk.header.clone(),
            lines: hunk.lines.clone(),
        }
    }

    // Convert requirement changes
    let mut requirement_changes: Vec<RequirementChangesJson> = change_mapping
        .requirement_changes
        .values()
        .map(|req_change| RequirementChangesJson {
            requirement: req_change.requirement.clone(),
            implementations: req_change
                .implementations
                .iter()
                .map(|impl_change| ImplementationChangeJson {
                    implementation: impl_change.implementation.clone(),
                    hunks: impl_change.hunks.iter().map(hunk_to_json).collect(),
                })
                .collect(),
        })
        .collect();

    // Sort by requirement ID for consistent output
    requirement_changes.sort_by(|a, b| a.requirement.id.cmp(&b.requirement.id));

    // Convert orphaned changes
    let orphaned_changes: Vec<OrphanedChangeJson> = change_mapping
        .orphaned_changes
        .iter()
        .map(|orphaned| OrphanedChangeJson {
            file_path: orphaned.file_path.display().to_string(),
            hunks: orphaned.hunks.iter().map(hunk_to_json).collect(),
        })
        .collect();

    CodeChangesJson {
        requirement_changes,
        orphaned_changes,
    }
}

/// Check if two annotations are different.
///
/// Two annotations are considered different if they have different:
/// - node_type
/// - attributes
/// - location (relative file path or line range)
fn annotations_differ(old: &Annotation, new: &Annotation, old_root: &std::path::Path, new_root: &std::path::Path) -> bool {
    // Check node type
    if old.node_type != new.node_type {
        return true;
    }

    // Check attributes
    if old.attributes != new.attributes {
        return true;
    }

    // Check location (file path or line range)
    // Compare relative paths instead of absolute paths
    let old_relative = old.location.file_path.strip_prefix(old_root).unwrap_or(&old.location.file_path);
    let new_relative = new.location.file_path.strip_prefix(new_root).unwrap_or(&new.location.file_path);

    if old_relative != new_relative {
        return true;
    }

    if old.location.start_line != new.location.start_line {
        return true;
    }

    if old.location.end_line != new.location.end_line {
        return true;
    }

    // Don't compare columns - they might change with formatting
    // but don't constitute a semantic change to the requirement

    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::{AnnotationId, NodeType, SourceLocation};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::str::FromStr;

    fn make_annotation(id: &str, node_type: &str, file: &str, line: usize) -> Annotation {
        Annotation {
            id: AnnotationId::from_str(id).unwrap(),
            node_type: NodeType::from_str(node_type).unwrap(),
            location: SourceLocation {
                file_path: PathBuf::from(file),
                start_line: line,
                end_line: line,
                start_column: 0,
                end_column: 10,
            },
            attributes: HashMap::new(),
            requirements: Vec::new(),
        }
    }

    #[test]
    fn test_diff_no_changes() {
        let ann1 = make_annotation("req-1", "requirement", "design/test.md", 1);
        let ann2 = make_annotation("req-2", "requirement", "design/test.md", 2);

        let old_graph = Graph::build(vec![ann1.clone(), ann2.clone()]).unwrap();
        let new_graph = Graph::build(vec![ann1, ann2]).unwrap();

        let root = PathBuf::from(".");
        let diff = compute_diff(&old_graph, &new_graph, &root, &root);

        assert_eq!(diff.new_requirements.len(), 0);
        assert_eq!(diff.deleted_requirements.len(), 0);
        assert_eq!(diff.changed_requirements.len(), 0);
        assert_eq!(diff.unchanged_requirements.len(), 2);
        assert!(!diff.has_changes());
    }

    #[test]
    fn test_diff_new_requirement() {
        let ann1 = make_annotation("req-1", "requirement", "design/test.md", 1);
        let ann2 = make_annotation("req-2", "requirement", "design/test.md", 2);

        let old_graph = Graph::build(vec![ann1.clone()]).unwrap();
        let new_graph = Graph::build(vec![ann1, ann2.clone()]).unwrap();

        let root = PathBuf::from(".");
        let diff = compute_diff(&old_graph, &new_graph, &root, &root);

        assert_eq!(diff.new_requirements.len(), 1);
        assert_eq!(diff.new_requirements[0].id, ann2.id);
        assert_eq!(diff.deleted_requirements.len(), 0);
        assert_eq!(diff.changed_requirements.len(), 0);
        assert_eq!(diff.unchanged_requirements.len(), 1);
        assert!(diff.has_changes());
    }

    #[test]
    fn test_diff_deleted_requirement() {
        let ann1 = make_annotation("req-1", "requirement", "design/test.md", 1);
        let ann2 = make_annotation("req-2", "requirement", "design/test.md", 2);

        let old_graph = Graph::build(vec![ann1.clone(), ann2.clone()]).unwrap();
        let new_graph = Graph::build(vec![ann1]).unwrap();

        let root = PathBuf::from(".");
        let diff = compute_diff(&old_graph, &new_graph, &root, &root);

        assert_eq!(diff.new_requirements.len(), 0);
        assert_eq!(diff.deleted_requirements.len(), 1);
        assert_eq!(diff.deleted_requirements[0].id, ann2.id);
        assert_eq!(diff.changed_requirements.len(), 0);
        assert_eq!(diff.unchanged_requirements.len(), 1);
        assert!(diff.has_changes());
    }

    #[test]
    fn test_diff_changed_requirement() {
        let ann1 = make_annotation("req-1", "requirement", "design/test.md", 1);
        let mut ann1_changed = ann1.clone();
        ann1_changed.location.start_line = 5; // Changed location

        let old_graph = Graph::build(vec![ann1]).unwrap();
        let new_graph = Graph::build(vec![ann1_changed]).unwrap();

        let root = PathBuf::from(".");
        let diff = compute_diff(&old_graph, &new_graph, &root, &root);

        assert_eq!(diff.new_requirements.len(), 0);
        assert_eq!(diff.deleted_requirements.len(), 0);
        assert_eq!(diff.changed_requirements.len(), 1);
        assert_eq!(diff.unchanged_requirements.len(), 0);
        assert!(diff.has_changes());

        let (old, new) = &diff.changed_requirements[0];
        assert_eq!(old.location.start_line, 1);
        assert_eq!(new.location.start_line, 5);
    }
}
