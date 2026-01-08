use std::collections::HashMap;
use thiserror::Error;

use crate::annotation::{
    Annotation, AnnotationId, AttributeName, AttributeValue, EdgeTypeName, NodeReference,
    SourceLocation,
};
use crate::config::Config;

#[derive(Error, Debug)]
pub enum GraphError {
    #[error(
        "Duplicate annotation ID: {id} (first at {first_location}, duplicate at {duplicate_location})"
    )]
    DuplicateId {
        id: AnnotationId,
        first_location: String,
        duplicate_location: String,
    },

    #[error("Implementation {impl_id} references non-existent requirement: {req_id}")]
    MissingRequirement {
        impl_id: AnnotationId,
        req_id: AnnotationId,
    },

    #[error("Invalid node type '{node_type}' at {location}. Valid types: {valid_types}")]
    InvalidNodeType {
        node_type: String,
        location: String,
        valid_types: String,
    },

    #[error("Invalid edge: node {from_id} (type '{from_type}') cannot have '{edge_type}' edges. Expected 'from' type: '{expected_from}'")]
    InvalidEdgeSource {
        from_id: AnnotationId,
        from_type: String,
        edge_type: String,
        expected_from: String,
    },

    #[error("Invalid edge: {from_id} points to {to_id} (type '{to_type}') via '{edge_type}'. Expected 'to' type: '{expected_to}'")]
    InvalidEdgeTarget {
        from_id: AnnotationId,
        to_id: AnnotationId,
        to_type: String,
        edge_type: String,
        expected_to: String,
    },
}

/// Non-fatal issues detected during graph building.
/// The graph is still usable, but these issues should be reported/resolved.
#[derive(Debug, Clone)]
pub enum GraphIssue {
    /// A reference that doesn't match any annotation in the graph.
    DanglingReference {
        source: NodeReference,
        attribute: AttributeName,
        target: NodeReference,
    },
    /// A reference that matches multiple annotations (ambiguous).
    AmbiguousReference {
        source: NodeReference,
        attribute: AttributeName,
        target: NodeReference,
        candidates: Vec<NodeReference>,
    },
    /// Multiple annotations with the same NodeReference.
    DuplicateDefinition {
        node_reference: NodeReference,
        locations: Vec<SourceLocation>,
    },
}

/// A graph of annotations with nodes indexed by NodeReference and typed edges between nodes.
#[derive(Debug)]
pub struct Graph {
    /// Annotations indexed by their NodeReference.
    /// Multiple annotations may share the same NodeReference (e.g., duplicate WIP definitions).
    nodes: HashMap<NodeReference, Vec<Annotation>>,
    /// Edges between node references, organized by edge type.
    edges: HashMap<EdgeTypeName, HashMap<NodeReference, Vec<NodeReference>>>,
    /// Issues detected during graph building (non-fatal).
    issues: Vec<GraphIssue>,
}

impl Graph {
    /// Build a graph from a list of annotations.
    ///
    /// This is a tolerant build that collects issues instead of failing:
    /// - Duplicate definitions are recorded as issues
    /// - Dangling references are recorded as issues
    /// - Ambiguous references are recorded as issues
    ///
    /// Node types are still validated against the config and will cause errors.
    pub fn build(annotations: Vec<Annotation>, config: &Config) -> Result<Self, GraphError> {
        let mut nodes: HashMap<NodeReference, Vec<Annotation>> = HashMap::new();
        let mut edges: HashMap<EdgeTypeName, HashMap<NodeReference, Vec<NodeReference>>> =
            HashMap::new();
        let mut issues: Vec<GraphIssue> = Vec::new();

        // First pass: add all nodes, collect duplicates as issues
        for annotation in annotations {
            // Validate node type against config
            if !config.node_types.contains(&annotation.node_type) {
                return Err(GraphError::InvalidNodeType {
                    node_type: annotation.node_type.to_string(),
                    location: annotation.location.display(),
                    valid_types: config
                        .node_types
                        .iter()
                        .map(|t| t.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                });
            }

            let node_ref = annotation.node_reference();
            nodes.entry(node_ref).or_default().push(annotation);
        }

        // Check for duplicate definitions and record as issues
        for (node_ref, anns) in &nodes {
            if anns.len() > 1 {
                issues.push(GraphIssue::DuplicateDefinition {
                    node_reference: node_ref.clone(),
                    locations: anns.iter().map(|a| a.location.clone()).collect(),
                });
            }
        }

        // Second pass: build edges based on config.edge_types
        for (edge_type_name, edge_type) in &config.edge_types {
            let mut edge_map: HashMap<NodeReference, Vec<NodeReference>> = HashMap::new();

            // Find all nodes matching the 'from' type
            for (node_ref, anns) in &nodes {
                // Skip nodes with duplicate definitions - don't create edges from ambiguous sources.
                // The duplicate is already recorded as a GraphIssue::DuplicateDefinition.
                if anns.len() > 1 {
                    continue;
                }

                let annotation = &anns[0];

                if annotation.node_type != edge_type.from {
                    continue;
                }

                // Read the attribute specified by this edge type - only process References
                let Some(AttributeValue::References(refs)) =
                    annotation.attributes.get(&edge_type.attribute)
                else {
                    continue;
                };

                let mut target_refs = Vec::new();

                for spanned_ref in refs {
                    let target_ref = &spanned_ref.value;

                    // Find matching nodes
                    let matches: Vec<&NodeReference> = nodes
                        .keys()
                        .filter(|candidate| target_ref.matches(candidate))
                        .collect();

                    match matches.len() {
                        0 => {
                            // Dangling reference
                            issues.push(GraphIssue::DanglingReference {
                                source: node_ref.clone(),
                                attribute: edge_type.attribute.clone(),
                                target: target_ref.clone(),
                            });
                        }
                        1 => {
                            let matched_ref = matches[0];

                            // Validate target type matches edge_type.to
                            if matched_ref.node_type() != &edge_type.to {
                                // Type mismatch - record as dangling
                                issues.push(GraphIssue::DanglingReference {
                                    source: node_ref.clone(),
                                    attribute: edge_type.attribute.clone(),
                                    target: target_ref.clone(),
                                });
                            } else {
                                target_refs.push(matched_ref.clone());
                            }
                        }
                        _ => {
                            // Ambiguous reference
                            issues.push(GraphIssue::AmbiguousReference {
                                source: node_ref.clone(),
                                attribute: edge_type.attribute.clone(),
                                target: target_ref.clone(),
                                candidates: matches.into_iter().cloned().collect(),
                            });
                        }
                    }
                }

                if !target_refs.is_empty() {
                    edge_map.insert(node_ref.clone(), target_refs);
                }
            }

            if !edge_map.is_empty() {
                edges.insert(edge_type_name.clone(), edge_map);
            }
        }

        Ok(Self {
            nodes,
            edges,
            issues,
        })
    }

    /// Get the total number of unique NodeReferences in the graph.
    #[expect(dead_code)]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Get annotations by their NodeReference.
    pub fn get_by_reference(&self, node_ref: &NodeReference) -> Vec<&Annotation> {
        self.nodes
            .get(node_ref)
            .map(|anns| anns.iter().collect())
            .unwrap_or_default()
    }

    /// Get a specific annotation by its AnnotationId.
    /// Returns the first annotation with this ID (there should only be one for resolved IDs).
    pub fn get_annotation(&self, id: &AnnotationId) -> Option<&Annotation> {
        for anns in self.nodes.values() {
            for ann in anns {
                if ann.annotation_id() == Some(id) {
                    return Some(ann);
                }
            }
        }
        None
    }

    /// Get all annotations in the graph.
    pub fn all_annotations(&self) -> Vec<&Annotation> {
        self.nodes.values().flatten().collect()
    }

    /// Get outgoing edges of a specific type from a node.
    pub fn get_outgoing_edges(
        &self,
        edge_type: &EdgeTypeName,
        from: &NodeReference,
    ) -> Option<&Vec<NodeReference>> {
        self.edges.get(edge_type)?.get(from)
    }

    /// Get all edges of a specific type.
    pub fn get_all_edges_of_type(
        &self,
        edge_type: &EdgeTypeName,
    ) -> Option<&HashMap<NodeReference, Vec<NodeReference>>> {
        self.edges.get(edge_type)
    }

    /// Get all issues detected during graph building.
    pub fn issues(&self) -> &[GraphIssue] {
        &self.issues
    }

    /// Check if the graph has any issues.
    #[expect(dead_code)]
    pub fn has_issues(&self) -> bool {
        !self.issues.is_empty()
    }

    /// Iterate over all node references and their annotations.
    ///
    /// This is useful for finding WIP annotations (where the NodeReference is a `Wip` variant)
    /// or for building custom indexes over the graph.
    pub fn nodes_iter(&self) -> impl Iterator<Item = (&NodeReference, &Vec<Annotation>)> {
        self.nodes.iter()
    }

    /// Find all NodeReferences in the graph that match the given target reference.
    ///
    /// Uses `NodeReference::matches()` for comparison semantics:
    /// - Resolved references match by AnnotationId (description is ignored)
    /// - WIP references match by node_type + description (case-insensitive on description)
    /// - WIP never matches Resolved (use `find_by_prefix()` for prefix-based matching)
    pub fn find_matching(&self, target: &NodeReference) -> Vec<&NodeReference> {
        self.nodes
            .keys()
            .filter(|candidate| target.matches(candidate))
            .collect()
    }

    /// Find all NodeReferences in the graph that have the same prefix as the target.
    ///
    /// Uses `NodeReference::matches_prefix()` for comparison:
    /// - Matches by node_type + description (case-insensitive on description)
    /// - Works across WIP and Resolved references
    ///
    /// This is useful for wire-up where we need to find any annotation with a matching
    /// prefix, whether it's already resolved or still WIP.
    pub fn find_by_prefix(&self, target: &NodeReference) -> Vec<&NodeReference> {
        self.nodes
            .keys()
            .filter(|candidate| target.matches_prefix(candidate))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::{
        AnnotationId, AttributeName, AttributeValue, IdAttribute, NodeType, SourceLocation,
        SourceSpan, SpannedValue,
    };
    use crate::config::{Config, EdgeType};
    use std::collections::HashMap;
    use std::path::PathBuf;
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
                file_path: PathBuf::from("test.ts"),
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
    fn test_custom_edge_type() {
        // Create a custom config with "depends_on" edge from "task" to "task"
        let mut edge_types = HashMap::new();
        edge_types.insert(
            EdgeTypeName::from_str("depends_on").unwrap(),
            EdgeType {
                attribute: AttributeName::from_str("dependencies").unwrap(),
                from: NodeType::from_str("task").unwrap(),
                to: NodeType::from_str("task").unwrap(),
            },
        );

        let config = Config {
            node_types: vec![NodeType::from_str("task").unwrap()],
            edge_types,
            queries: HashMap::new(),
        };

        // Create annotations
        let task1 = make_annotation("task-1", "task", HashMap::new());
        let mut task2_attrs = HashMap::new();
        task2_attrs.insert(
            AttributeName::from_str("dependencies").unwrap(),
            make_ref_attr(vec![("task-1", "task")]),
        );
        let task2 = make_annotation("task-2", "task", task2_attrs);

        // Build graph
        let graph = Graph::build(vec![task1, task2], &config).unwrap();

        // Verify edges were created
        let depends_edge = EdgeTypeName::from_str("depends_on").unwrap();
        let edges = graph.get_all_edges_of_type(&depends_edge).unwrap();

        let task2_ref = make_node_ref("task-2", "task");
        let task1_ref = make_node_ref("task-1", "task");

        assert_eq!(edges.len(), 1);
        assert_eq!(edges.get(&task2_ref).unwrap(), &vec![task1_ref]);
    }

    #[test]
    fn test_multiple_edge_types() {
        // Create config with two different edge types
        let mut edge_types = HashMap::new();
        edge_types.insert(
            EdgeTypeName::from_str("implements").unwrap(),
            EdgeType {
                attribute: AttributeName::from_str("requirements").unwrap(),
                from: NodeType::from_str("implementation").unwrap(),
                to: NodeType::from_str("requirement").unwrap(),
            },
        );
        edge_types.insert(
            EdgeTypeName::from_str("tests").unwrap(),
            EdgeType {
                attribute: AttributeName::from_str("test_targets").unwrap(),
                from: NodeType::from_str("test").unwrap(),
                to: NodeType::from_str("implementation").unwrap(),
            },
        );

        let config = Config {
            node_types: vec![
                NodeType::from_str("requirement").unwrap(),
                NodeType::from_str("implementation").unwrap(),
                NodeType::from_str("test").unwrap(),
            ],
            edge_types,
            queries: HashMap::new(),
        };

        // Create annotations
        let req = make_annotation("req-1", "requirement", HashMap::new());
        let mut impl_attrs = HashMap::new();
        impl_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl_ann = make_annotation("impl-1", "implementation", impl_attrs);
        let mut test_attrs = HashMap::new();
        test_attrs.insert(
            AttributeName::from_str("test_targets").unwrap(),
            make_ref_attr(vec![("impl-1", "implementation")]),
        );
        let test = make_annotation("test-1", "test", test_attrs);

        // Build graph
        let graph = Graph::build(vec![req, impl_ann, test], &config).unwrap();

        // Verify both edge types were created
        let implements_edge = EdgeTypeName::from_str("implements").unwrap();
        let tests_edge = EdgeTypeName::from_str("tests").unwrap();

        assert!(graph.get_all_edges_of_type(&implements_edge).is_some());
        assert!(graph.get_all_edges_of_type(&tests_edge).is_some());

        let implements_edges = graph.get_all_edges_of_type(&implements_edge).unwrap();
        let tests_edges = graph.get_all_edges_of_type(&tests_edge).unwrap();

        assert_eq!(implements_edges.len(), 1);
        assert_eq!(tests_edges.len(), 1);
    }

    #[test]
    fn test_edge_validation_wrong_target_type() {
        let mut edge_types = HashMap::new();
        edge_types.insert(
            EdgeTypeName::from_str("implements").unwrap(),
            EdgeType {
                attribute: AttributeName::from_str("requirements").unwrap(),
                from: NodeType::from_str("implementation").unwrap(),
                to: NodeType::from_str("requirement").unwrap(),
            },
        );

        let config = Config {
            node_types: vec![
                NodeType::from_str("requirement").unwrap(),
                NodeType::from_str("implementation").unwrap(),
            ],
            edge_types,
            queries: HashMap::new(),
        };

        // Create implementation pointing to another implementation (wrong type)
        let impl1 = make_annotation("impl-1", "implementation", HashMap::new());
        let mut impl2_attrs = HashMap::new();
        impl2_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("impl-1", "implementation")]),
        );
        let impl2 = make_annotation("impl-2", "implementation", impl2_attrs);

        // Build succeeds but records an issue (tolerant graph building)
        let graph = Graph::build(vec![impl1, impl2], &config).unwrap();

        // No edges should be created due to type mismatch
        let implements_edge = EdgeTypeName::from_str("implements").unwrap();
        assert!(graph.get_all_edges_of_type(&implements_edge).is_none());

        // Should have a dangling reference issue (wrong type = dangling)
        assert_eq!(graph.issues().len(), 1);
        assert!(matches!(
            &graph.issues()[0],
            GraphIssue::DanglingReference { .. }
        ));
    }

    #[test]
    fn test_edge_validation_missing_target() {
        let config = Config::default_config();

        // Create implementation pointing to non-existent requirement
        let mut impl_attrs = HashMap::new();
        impl_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("nonexistent-req", "requirement")]),
        );
        let impl_ann = make_annotation("impl-1", "implementation", impl_attrs);

        // Build succeeds but records an issue (tolerant graph building)
        let graph = Graph::build(vec![impl_ann], &config).unwrap();

        // Should have a dangling reference issue
        assert_eq!(graph.issues().len(), 1);
        assert!(matches!(
            &graph.issues()[0],
            GraphIssue::DanglingReference { .. }
        ));
    }

    #[test]
    fn test_duplicate_definition_recorded_as_issue() {
        let config = Config::default_config();

        // Create two annotations with the same ID
        let ann1 = make_annotation("req-1", "requirement", HashMap::new());
        let ann2 = make_annotation("req-1", "requirement", HashMap::new());

        // Build succeeds but records a duplicate definition issue
        let graph = Graph::build(vec![ann1, ann2], &config).unwrap();

        assert_eq!(graph.issues().len(), 1);
        assert!(matches!(
            &graph.issues()[0],
            GraphIssue::DuplicateDefinition { locations, .. } if locations.len() == 2
        ));
    }

    #[test]
    fn test_duplicate_source_skips_edge_creation() {
        let config = Config::default_config();

        // Create a requirement
        let req = make_annotation("req-1", "requirement", HashMap::new());

        // Create two implementations with the same ID, both referencing the requirement
        let mut impl_attrs = HashMap::new();
        impl_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl1 = make_annotation("impl-dup", "implementation", impl_attrs.clone());
        let impl2 = make_annotation("impl-dup", "implementation", impl_attrs);

        let graph = Graph::build(vec![req, impl1, impl2], &config).unwrap();

        // Should have a duplicate definition issue
        assert_eq!(graph.issues().len(), 1);
        assert!(matches!(
            &graph.issues()[0],
            GraphIssue::DuplicateDefinition { .. }
        ));

        // No edges should be created from the duplicate implementations
        let implements_edge = EdgeTypeName::from_str("implements").unwrap();
        assert!(graph.get_all_edges_of_type(&implements_edge).is_none());
    }

    fn make_wip_annotation(
        description: Option<&str>,
        node_type: &str,
        attributes: HashMap<AttributeName, AttributeValue>,
    ) -> Annotation {
        Annotation {
            id_spans: vec![SpannedValue::new(
                IdAttribute::Wip {
                    description: description.map(|s| s.to_string()),
                },
                SourceSpan::new(0, 10),
            )],
            node_type: NodeType::from_str(node_type).unwrap(),
            location: SourceLocation {
                file_path: PathBuf::from("test.ts"),
                start_line: 1,
                end_line: 1,
                start_column: 0,
                end_column: 10,
            },
            attributes,
        }
    }

    fn make_wip_node_ref(description: Option<&str>, node_type: &str) -> NodeReference {
        NodeReference::Wip {
            node_type: NodeType::from_str(node_type).unwrap(),
            description: description.map(|s| s.to_string()),
        }
    }

    #[test]
    fn test_nodes_iter_returns_all_node_references() {
        let config = Config::default_config();

        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let req2 = make_annotation("req-2", "requirement", HashMap::new());
        let impl1 = make_annotation("impl-1", "implementation", HashMap::new());

        let graph = Graph::build(vec![req1, req2, impl1], &config).unwrap();

        let node_refs: Vec<_> = graph.nodes_iter().collect();
        assert_eq!(node_refs.len(), 3);

        // Check that we can find each expected node reference
        let req1_ref = make_node_ref("req-1", "requirement");
        let req2_ref = make_node_ref("req-2", "requirement");
        let impl1_ref = make_node_ref("impl-1", "implementation");

        assert!(node_refs.iter().any(|(r, _)| **r == req1_ref));
        assert!(node_refs.iter().any(|(r, _)| **r == req2_ref));
        assert!(node_refs.iter().any(|(r, _)| **r == impl1_ref));
    }

    #[test]
    fn test_nodes_iter_includes_wip_annotations() {
        let config = Config::default_config();

        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let wip_req = make_wip_annotation(Some("login"), "requirement", HashMap::new());

        let graph = Graph::build(vec![req1, wip_req], &config).unwrap();

        let node_refs: Vec<_> = graph.nodes_iter().collect();
        assert_eq!(node_refs.len(), 2);

        // Check that we can identify the WIP node
        let wip_count = node_refs
            .iter()
            .filter(|(r, _)| matches!(r, NodeReference::Wip { .. }))
            .count();
        assert_eq!(wip_count, 1);
    }

    #[test]
    fn test_find_matching_exact_resolved_match() {
        let config = Config::default_config();

        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let req2 = make_annotation("req-2", "requirement", HashMap::new());

        let graph = Graph::build(vec![req1, req2], &config).unwrap();

        // Search for req-1
        let target = make_node_ref("req-1", "requirement");
        let matches = graph.find_matching(&target);

        assert_eq!(matches.len(), 1);
        assert_eq!(*matches[0], target);
    }

    #[test]
    fn test_find_matching_wip_does_not_match_resolved() {
        let config = Config::default_config();

        // Create a resolved annotation with description "login"
        let mut req = make_annotation("a1b2c3d4", "requirement", HashMap::new());
        req.id_spans = vec![SpannedValue::new(
            IdAttribute::Resolved {
                description: Some("login".to_string()),
                id: AnnotationId::from_str("a1b2c3d4").unwrap(),
            },
            SourceSpan::new(0, 10),
        )];

        let graph = Graph::build(vec![req], &config).unwrap();

        // Search using a WIP reference - should NOT match resolved (use find_by_prefix for that)
        let target = make_wip_node_ref(Some("login"), "requirement");
        let matches = graph.find_matching(&target);

        assert_eq!(matches.len(), 0);
    }

    #[test]
    fn test_find_by_prefix_wip_matches_resolved() {
        let config = Config::default_config();

        // Create a resolved annotation with description "login"
        let mut req = make_annotation("a1b2c3d4", "requirement", HashMap::new());
        req.id_spans = vec![SpannedValue::new(
            IdAttribute::Resolved {
                description: Some("login".to_string()),
                id: AnnotationId::from_str("a1b2c3d4").unwrap(),
            },
            SourceSpan::new(0, 10),
        )];

        let graph = Graph::build(vec![req], &config).unwrap();

        // Search using a WIP reference with same prefix
        let target = make_wip_node_ref(Some("login"), "requirement");
        let matches = graph.find_by_prefix(&target);

        assert_eq!(matches.len(), 1);
        // The match should be the resolved annotation
        assert!(matches!(matches[0], NodeReference::Resolved { .. }));
    }

    #[test]
    fn test_find_by_prefix_case_insensitive() {
        let config = Config::default_config();

        // Create annotation with lowercase description
        let mut req = make_annotation("a1b2c3d4", "requirement", HashMap::new());
        req.id_spans = vec![SpannedValue::new(
            IdAttribute::Resolved {
                description: Some("user-login".to_string()),
                id: AnnotationId::from_str("a1b2c3d4").unwrap(),
            },
            SourceSpan::new(0, 10),
        )];

        let graph = Graph::build(vec![req], &config).unwrap();

        // Search with uppercase description
        let target = make_wip_node_ref(Some("USER-LOGIN"), "requirement");
        let matches = graph.find_by_prefix(&target);

        assert_eq!(matches.len(), 1);
    }

    #[test]
    fn test_find_by_prefix_no_matches() {
        let config = Config::default_config();

        let req = make_annotation("req-1", "requirement", HashMap::new());
        let graph = Graph::build(vec![req], &config).unwrap();

        // Search for non-existent prefix
        let target = make_wip_node_ref(Some("nonexistent"), "requirement");
        let matches = graph.find_by_prefix(&target);

        assert!(matches.is_empty());
    }

    #[test]
    fn test_find_by_prefix_multiple_matches() {
        let config = Config::default_config();

        // Create a WIP and a resolved annotation with the same prefix
        let wip = make_wip_annotation(Some("login"), "requirement", HashMap::new());

        let mut resolved = make_annotation("a1b2c3d4", "requirement", HashMap::new());
        resolved.id_spans = vec![SpannedValue::new(
            IdAttribute::Resolved {
                description: Some("login".to_string()),
                id: AnnotationId::from_str("a1b2c3d4").unwrap(),
            },
            SourceSpan::new(0, 10),
        )];

        let graph = Graph::build(vec![wip, resolved], &config).unwrap();

        // Search for the prefix - should match both
        let target = make_wip_node_ref(Some("login"), "requirement");
        let matches = graph.find_by_prefix(&target);

        assert_eq!(matches.len(), 2);
    }

    #[test]
    fn test_find_matching_no_matches() {
        let config = Config::default_config();

        let req = make_annotation("req-1", "requirement", HashMap::new());
        let graph = Graph::build(vec![req], &config).unwrap();

        // Search for non-existent annotation
        let target = make_node_ref("nonexistent", "requirement");
        let matches = graph.find_matching(&target);

        assert!(matches.is_empty());
    }

    #[test]
    fn test_find_matching_multiple_matches() {
        let config = Config::default_config();

        // Create two WIP annotations with the same prefix
        let wip1 = make_wip_annotation(Some("login"), "requirement", HashMap::new());
        let wip2 = make_wip_annotation(Some("login"), "requirement", HashMap::new());

        let graph = Graph::build(vec![wip1, wip2], &config).unwrap();

        // Search for the WIP prefix - should match the one NodeReference (which has 2 annotations)
        let target = make_wip_node_ref(Some("login"), "requirement");
        let matches = graph.find_matching(&target);

        // Both annotations share the same NodeReference, so we get 1 match
        assert_eq!(matches.len(), 1);

        // But the graph should have recorded a duplicate definition issue
        assert_eq!(graph.issues().len(), 1);
        assert!(matches!(
            &graph.issues()[0],
            GraphIssue::DuplicateDefinition { .. }
        ));
    }

    #[test]
    fn test_find_matching_wip_matches_wip() {
        let config = Config::default_config();

        // Create a WIP annotation
        let wip = make_wip_annotation(Some("auth"), "requirement", HashMap::new());

        let graph = Graph::build(vec![wip], &config).unwrap();

        // Search using a WIP reference with same prefix
        let target = make_wip_node_ref(Some("auth"), "requirement");
        let matches = graph.find_matching(&target);

        assert_eq!(matches.len(), 1);
        assert!(matches!(matches[0], NodeReference::Wip { .. }));
    }
}
