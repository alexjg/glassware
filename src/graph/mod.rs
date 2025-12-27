use std::collections::HashMap;
use std::str::FromStr;
use thiserror::Error;

use crate::annotation::{Annotation, AnnotationId, EdgeTypeName};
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

/// A graph of annotations with nodes indexed by ID and typed edges between nodes.
#[derive(Debug)]
pub struct Graph {
    /// All annotations indexed by their ID.
    nodes: HashMap<AnnotationId, Annotation>,
    /// Edges organized by edge type, then from source ID to target IDs.
    edges: HashMap<EdgeTypeName, HashMap<AnnotationId, Vec<AnnotationId>>>,
}

impl Graph {
    /// Build a graph from a list of annotations.
    ///
    /// Validates annotations against the provided configuration:
    /// - Node types must be defined in config.node_types
    /// - Edges must match config.edge_types (from/to types and attributes)
    pub fn build(annotations: Vec<Annotation>, config: &Config) -> Result<Self, GraphError> {
        let mut nodes: HashMap<AnnotationId, Annotation> = HashMap::new();
        let mut edges: HashMap<EdgeTypeName, HashMap<AnnotationId, Vec<AnnotationId>>> =
            HashMap::new();

        // First pass: add all nodes, check for duplicates, and validate node types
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

            if let Some(existing) = nodes.get(&annotation.id) {
                return Err(GraphError::DuplicateId {
                    id: annotation.id.clone(),
                    first_location: existing.location.display(),
                    duplicate_location: annotation.location.display(),
                });
            }
            nodes.insert(annotation.id.clone(), annotation);
        }

        // Second pass: build edges based on config.edge_types
        for (edge_type_name, edge_type) in &config.edge_types {
            let mut edge_map: HashMap<AnnotationId, Vec<AnnotationId>> = HashMap::new();

            // Find all nodes matching the 'from' type
            for (node_id, annotation) in &nodes {
                if annotation.node_type != edge_type.from {
                    continue;
                }

                // Read the attribute specified by this edge type
                if let Some(attr_values) = annotation.attributes.get(edge_type.attribute.as_str())
                {
                    let mut target_ids = Vec::new();

                    // Parse attribute values as AnnotationIds
                    for value_str in attr_values {
                        let target_id = AnnotationId::from_str(value_str.trim()).map_err(|_| {
                            GraphError::MissingRequirement {
                                impl_id: node_id.clone(),
                                req_id: AnnotationId::from_str("invalid").unwrap(),
                            }
                        })?;

                        // Validate target exists
                        let target_node = nodes.get(&target_id).ok_or_else(|| {
                            GraphError::MissingRequirement {
                                impl_id: node_id.clone(),
                                req_id: target_id.clone(),
                            }
                        })?;

                        // Validate target type matches edge_type.to
                        if target_node.node_type != edge_type.to {
                            return Err(GraphError::InvalidEdgeTarget {
                                from_id: node_id.clone(),
                                to_id: target_id.clone(),
                                to_type: target_node.node_type.to_string(),
                                edge_type: edge_type_name.to_string(),
                                expected_to: edge_type.to.to_string(),
                            });
                        }

                        target_ids.push(target_id);
                    }

                    if !target_ids.is_empty() {
                        edge_map.insert(node_id.clone(), target_ids);
                    }
                }
            }

            if !edge_map.is_empty() {
                edges.insert(edge_type_name.clone(), edge_map);
            }
        }

        Ok(Self { nodes, edges })
    }

    /// Get the total number of nodes in the graph.
    #[expect(dead_code)]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Get a specific annotation by its ID.
    pub fn get_annotation(&self, id: &AnnotationId) -> Option<&Annotation> {
        self.nodes.get(id)
    }

    /// Get all annotations in the graph.
    pub fn all_annotations(&self) -> Vec<&Annotation> {
        self.nodes.values().collect()
    }

    /// Get outgoing edges of a specific type from a node.
    pub fn get_outgoing_edges(
        &self,
        edge_type: &EdgeTypeName,
        from: &AnnotationId,
    ) -> Option<&Vec<AnnotationId>> {
        self.edges.get(edge_type)?.get(from)
    }

    /// Get all edges of a specific type.
    pub fn get_all_edges_of_type(
        &self,
        edge_type: &EdgeTypeName,
    ) -> Option<&HashMap<AnnotationId, Vec<AnnotationId>>> {
        self.edges.get(edge_type)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::{AnnotationId, AttributeName, NodeType, SourceLocation};
    use crate::config::{Config, EdgeType};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::str::FromStr;

    fn make_annotation(
        id: &str,
        node_type: &str,
        attributes: HashMap<String, Vec<String>>,
    ) -> Annotation {
        Annotation {
            id: AnnotationId::from_str(id).unwrap(),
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
        task2_attrs.insert("dependencies".to_string(), vec!["task-1".to_string()]);
        let task2 = make_annotation("task-2", "task", task2_attrs);

        // Build graph
        let graph = Graph::build(vec![task1, task2], &config).unwrap();

        // Verify edges were created
        let depends_edge = EdgeTypeName::from_str("depends_on").unwrap();
        let edges = graph.get_all_edges_of_type(&depends_edge).unwrap();

        let task2_id = AnnotationId::from_str("task-2").unwrap();
        let task1_id = AnnotationId::from_str("task-1").unwrap();

        assert_eq!(edges.len(), 1);
        assert_eq!(edges.get(&task2_id).unwrap(), &vec![task1_id]);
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
        impl_attrs.insert("requirements".to_string(), vec!["req-1".to_string()]);
        let impl_ann = make_annotation("impl-1", "implementation", impl_attrs);
        let mut test_attrs = HashMap::new();
        test_attrs.insert("test_targets".to_string(), vec!["impl-1".to_string()]);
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
        impl2_attrs.insert("requirements".to_string(), vec!["impl-1".to_string()]);
        let impl2 = make_annotation("impl-2", "implementation", impl2_attrs);

        // Build should fail due to type mismatch
        let result = Graph::build(vec![impl1, impl2], &config);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), GraphError::InvalidEdgeTarget { .. }));
    }

    #[test]
    fn test_edge_validation_missing_target() {
        let config = Config::default_config();

        // Create implementation pointing to non-existent requirement
        let mut impl_attrs = HashMap::new();
        impl_attrs.insert(
            "requirements".to_string(),
            vec!["nonexistent-req".to_string()],
        );
        let impl_ann = make_annotation("impl-1", "implementation", impl_attrs);

        // Build should fail due to missing target
        let result = Graph::build(vec![impl_ann], &config);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), GraphError::MissingRequirement { .. }));
    }
}
