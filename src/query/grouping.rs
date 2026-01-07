//! Grouping logic for query results.

use std::collections::HashMap;
use std::path::Path;

use crate::annotation::NodeReference;
use crate::filter::{evaluate_path, parse_path};
use crate::graph::Graph;

use super::{resolve_node, ResolvedNode};

/// Mode for handling nodes that belong to multiple groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum GroupMode {
    /// Node appears only in the first matching group.
    Unique,
    /// Node appears in all matching groups (default).
    #[default]
    Duplicate,
}

impl std::str::FromStr for GroupMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "unique" => Ok(GroupMode::Unique),
            "duplicate" => Ok(GroupMode::Duplicate),
            _ => Err(format!(
                "Invalid group mode '{}'. Expected 'unique' or 'duplicate'",
                s
            )),
        }
    }
}

/// A group of nodes sharing a common group key.
#[derive(Debug)]
pub(super) struct Group<'a> {
    /// The annotation that serves as the group key (None for ungrouped nodes).
    pub key: Option<ResolvedNode<'a>>,
    /// The nodes belonging to this group.
    pub members: Vec<ResolvedNode<'a>>,
}

/// Result of grouping query results.
#[derive(Debug)]
pub(super) struct GroupedResult<'a> {
    /// The query name.
    pub query_name: String,
    /// The groups (including an optional ungrouped bucket).
    pub groups: Vec<Group<'a>>,
}

/// Group query results by a path expression.
///
/// For each matched node, evaluates the group_by path to find group key nodes,
/// then collects nodes into groups keyed by those annotations.
pub(crate) fn group_results<'a>(
    query_name: &str,
    matched_refs: &[NodeReference],
    group_by: &str,
    graph: &'a Graph,
    root: &Path,
    mode: GroupMode,
) -> Result<GroupedResult<'a>, String> {
    // Parse the group_by path expression
    let path = parse_path(group_by).map_err(|e| format!("Invalid group_by path: {}", e))?;

    // Build groups: map from group key NodeReference to list of member nodes
    let mut groups_map: HashMap<NodeReference, Vec<ResolvedNode<'a>>> = HashMap::new();
    let mut ungrouped: Vec<ResolvedNode<'a>> = Vec::new();

    // Track which nodes have been assigned to a group (for unique mode)
    let mut assigned: std::collections::HashSet<NodeReference> = std::collections::HashSet::new();

    for node_ref in matched_refs {
        let annotations = graph.get_by_reference(node_ref);
        let Some(annotation) = annotations.first() else {
            continue;
        };

        let resolved = resolve_node(annotation, root);

        // Evaluate the path to find group keys
        let group_keys = evaluate_path(&path, annotation, graph);

        if group_keys.is_empty() {
            // No group keys found - add to ungrouped
            ungrouped.push(resolved);
        } else {
            match mode {
                GroupMode::Unique => {
                    // Add to first group only
                    if !assigned.contains(node_ref) {
                        let key_ref = group_keys[0].node_reference();
                        groups_map
                            .entry(key_ref)
                            .or_default()
                            .push(resolved);
                        assigned.insert(node_ref.clone());
                    }
                }
                GroupMode::Duplicate => {
                    // Add to all matching groups
                    for key in &group_keys {
                        groups_map
                            .entry(key.node_reference())
                            .or_default()
                            .push(resolve_node(annotation, root));
                    }
                }
            }
        }
    }

    // Convert groups_map to Vec<Group>, resolving the key annotations
    let mut groups: Vec<Group<'a>> = groups_map
        .into_iter()
        .filter_map(|(key_ref, members)| {
            let key_annotations = graph.get_by_reference(&key_ref);
            let key_annotation = key_annotations.first()?;
            Some(Group {
                key: Some(resolve_node(key_annotation, root)),
                members,
            })
        })
        .collect();

    // Sort groups by key for consistent output
    groups.sort_by(|a, b| {
        let a_ref = a.key.as_ref().map(|k| k.annotation.node_reference().to_source_string());
        let b_ref = b.key.as_ref().map(|k| k.annotation.node_reference().to_source_string());
        a_ref.cmp(&b_ref)
    });

    // Add ungrouped bucket if there are any
    if !ungrouped.is_empty() {
        groups.push(Group {
            key: None,
            members: ungrouped,
        });
    }

    Ok(GroupedResult {
        query_name: query_name.to_string(),
        groups,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::{
        Annotation, AnnotationId, AttributeName, AttributeValue, IdAttribute, NodeType,
        SourceLocation, SourceSpan, SpannedValue,
    };
    use crate::config::Config;
    use std::str::FromStr;

    fn make_annotation(
        id: &str,
        node_type: &str,
        attributes: HashMap<AttributeName, AttributeValue>,
    ) -> Annotation {
        Annotation {
            id_spans: vec![SpannedValue::new(
                IdAttribute::Resolved {
                    description: None,
                    id: AnnotationId::from_str(id).unwrap(),
                },
                SourceSpan::new(0, id.len()),
            )],
            node_type: NodeType::from_str(node_type).unwrap(),
            location: SourceLocation {
                file_path: std::path::PathBuf::from("test.rs"),
                start_line: 1,
                end_line: 1,
                start_column: 0,
                end_column: 10,
            },
            attributes,
        }
    }

    fn make_ref_attr(refs: Vec<(&str, &str)>) -> AttributeValue {
        AttributeValue::References(
            refs.into_iter()
                .map(|(id, node_type)| {
                    SpannedValue::new(
                        NodeReference::Resolved {
                            node_type: NodeType::from_str(node_type).unwrap(),
                            description: None,
                            id: AnnotationId::from_str(id).unwrap(),
                        },
                        SourceSpan::new(0, id.len()),
                    )
                })
                .collect(),
        )
    }

    fn make_node_ref(id: &str, node_type: &str) -> NodeReference {
        NodeReference::Resolved {
            node_type: NodeType::from_str(node_type).unwrap(),
            description: None,
            id: AnnotationId::from_str(id).unwrap(),
        }
    }

    #[test]
    fn test_group_mode_from_str() {
        assert_eq!(GroupMode::from_str("unique").unwrap(), GroupMode::Unique);
        assert_eq!(
            GroupMode::from_str("duplicate").unwrap(),
            GroupMode::Duplicate
        );
        assert_eq!(GroupMode::from_str("UNIQUE").unwrap(), GroupMode::Unique);
        assert!(GroupMode::from_str("invalid").is_err());
    }

    #[test]
    fn test_group_implementations_by_requirement() {
        let config = Config::default_config();

        // Create: req-1, req-2, impl-1 -> req-1, impl-2 -> req-2
        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let req2 = make_annotation("req-2", "requirement", HashMap::new());

        let mut impl1_attrs = HashMap::new();
        impl1_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl1 = make_annotation("impl-1", "implementation", impl1_attrs);

        let mut impl2_attrs = HashMap::new();
        impl2_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-2", "requirement")]),
        );
        let impl2 = make_annotation("impl-2", "implementation", impl2_attrs);

        let graph = Graph::build(vec![req1, req2, impl1, impl2], &config).unwrap();

        let matched_refs = vec![
            make_node_ref("impl-1", "implementation"),
            make_node_ref("impl-2", "implementation"),
        ];

        let result = group_results(
            "impls",
            &matched_refs,
            "outgoing.implements",
            &graph,
            Path::new(""),
            GroupMode::Unique,
        )
        .unwrap();

        assert_eq!(result.groups.len(), 2);

        // Find the req-1 group
        let req1_group = result
            .groups
            .iter()
            .find(|g| {
                g.key
                    .as_ref()
                    .map(|k| k.annotation.annotation_id().map(|id| id.to_string()) == Some("req-1".to_string()))
                    .unwrap_or(false)
            })
            .unwrap();
        assert_eq!(req1_group.members.len(), 1);
        assert_eq!(req1_group.members[0].annotation.annotation_id().unwrap().to_string(), "impl-1");

        // Find the req-2 group
        let req2_group = result
            .groups
            .iter()
            .find(|g| {
                g.key
                    .as_ref()
                    .map(|k| k.annotation.annotation_id().map(|id| id.to_string()) == Some("req-2".to_string()))
                    .unwrap_or(false)
            })
            .unwrap();
        assert_eq!(req2_group.members.len(), 1);
        assert_eq!(req2_group.members[0].annotation.annotation_id().unwrap().to_string(), "impl-2");
    }

    #[test]
    fn test_group_duplicate_mode() {
        let config = Config::default_config();

        // Create: req-1, req-2, impl-1 -> [req-1, req-2]
        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let req2 = make_annotation("req-2", "requirement", HashMap::new());

        let mut impl1_attrs = HashMap::new();
        impl1_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement"), ("req-2", "requirement")]),
        );
        let impl1 = make_annotation("impl-1", "implementation", impl1_attrs);

        let graph = Graph::build(vec![req1, req2, impl1], &config).unwrap();

        let matched_refs = vec![make_node_ref("impl-1", "implementation")];

        let result = group_results(
            "impls",
            &matched_refs,
            "outgoing.implements",
            &graph,
            Path::new(""),
            GroupMode::Duplicate,
        )
        .unwrap();

        // impl-1 should appear in both groups
        assert_eq!(result.groups.len(), 2);
        for group in &result.groups {
            assert_eq!(group.members.len(), 1);
            assert_eq!(group.members[0].annotation.annotation_id().unwrap().to_string(), "impl-1");
        }
    }

    #[test]
    fn test_group_unique_mode() {
        let config = Config::default_config();

        // Create: req-1, req-2, impl-1 -> [req-1, req-2]
        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let req2 = make_annotation("req-2", "requirement", HashMap::new());

        let mut impl1_attrs = HashMap::new();
        impl1_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement"), ("req-2", "requirement")]),
        );
        let impl1 = make_annotation("impl-1", "implementation", impl1_attrs);

        let graph = Graph::build(vec![req1, req2, impl1], &config).unwrap();

        let matched_refs = vec![make_node_ref("impl-1", "implementation")];

        let result = group_results(
            "impls",
            &matched_refs,
            "outgoing.implements",
            &graph,
            Path::new(""),
            GroupMode::Unique,
        )
        .unwrap();

        // impl-1 should appear in only one group
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].members.len(), 1);
    }

    #[test]
    fn test_ungrouped_nodes() {
        let config = Config::default_config();

        // Create impl with no requirements
        let impl1 = make_annotation("impl-1", "implementation", HashMap::new());

        let graph = Graph::build(vec![impl1], &config).unwrap();

        let matched_refs = vec![make_node_ref("impl-1", "implementation")];

        let result = group_results(
            "impls",
            &matched_refs,
            "outgoing.implements",
            &graph,
            Path::new(""),
            GroupMode::Unique,
        )
        .unwrap();

        // Should have one ungrouped group
        assert_eq!(result.groups.len(), 1);
        assert!(result.groups[0].key.is_none());
        assert_eq!(result.groups[0].members.len(), 1);
    }
}
