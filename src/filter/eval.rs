use crate::annotation::{Annotation, NodeReference};
use crate::graph::Graph;
use thiserror::Error;

use super::{CompOp, FilterExpr, PathExpr, Quantifier};

#[derive(Error, Debug)]
pub(crate) enum EvalError {
    #[error("Edge type not found in graph: {0}")]
    EdgeTypeNotFound(String),
}

impl FilterExpr {
    /// Evaluate this filter expression against an annotation node in the graph.
    pub fn matches(&self, node: &Annotation, graph: &Graph) -> bool {
        match self {
            FilterExpr::Type(node_type) => node.node_type == *node_type,

            FilterExpr::Exists(path) => {
                let results = evaluate_path(path, node, graph);
                !results.is_empty()
            }

            FilterExpr::Count(path, op, value) => {
                let results = evaluate_path(path, node, graph);
                let count = results.len();
                compare(count, *op, *value)
            }

            FilterExpr::And(left, right) => {
                left.matches(node, graph) && right.matches(node, graph)
            }

            FilterExpr::Or(left, right) => {
                left.matches(node, graph) || right.matches(node, graph)
            }

            FilterExpr::Not(expr) => !expr.matches(node, graph),

            FilterExpr::Quantifier(path, quantifier, filter) => {
                let results = evaluate_path(path, node, graph);
                match quantifier {
                    Quantifier::Any => results.iter().any(|n| filter.matches(n, graph)),
                    Quantifier::All => results.iter().all(|n| filter.matches(n, graph)),
                }
            }
        }
    }
}

/// Evaluate a path expression starting from a given annotation node.
///
/// Returns a vector of all annotations reachable via this path.
pub(crate) fn evaluate_path<'a>(path: &PathExpr, from: &'a Annotation, graph: &'a Graph) -> Vec<&'a Annotation> {
    // Get the NodeReference for graph lookups
    let from_ref = from.node_reference();

    // Get initial nodes based on direction
    let initial_nodes: Vec<&'a Annotation> = match path {
        PathExpr::Incoming { edge_type, .. } => {
            // Find all nodes that have outgoing edges to the current node
            graph
                .get_all_edges_of_type(edge_type)
                .map(|edge_map| {
                    edge_map
                        .iter()
                        .filter(|(_, target_refs)| target_refs.contains(&from_ref))
                        .flat_map(|(source_ref, _)| graph.get_by_reference(source_ref))
                        .collect()
                })
                .unwrap_or_default()
        }
        PathExpr::Outgoing { edge_type, .. } => {
            // Get outgoing edges from the current node
            graph
                .get_outgoing_edges(edge_type, &from_ref)
                .map(|target_refs| {
                    target_refs
                        .iter()
                        .flat_map(|target_ref| graph.get_by_reference(target_ref))
                        .collect()
                })
                .unwrap_or_default()
        }
    };

    // Extract common fields (both variants have the same fields)
    let (constraint, rest) = match path {
        PathExpr::Incoming { constraint, rest, .. } => (constraint, rest),
        PathExpr::Outgoing { constraint, rest, .. } => (constraint, rest),
    };

    // Apply constraint filter if present
    let filtered_nodes: Vec<&'a Annotation> = if let Some(constraint_filter) = constraint {
        initial_nodes
            .into_iter()
            .filter(|node| constraint_filter.matches(node, graph))
            .collect()
    } else {
        initial_nodes
    };

    // If there's a path continuation, evaluate it for each result
    if let Some(rest_path) = rest {
        filtered_nodes
            .into_iter()
            .flat_map(|node| evaluate_path(rest_path, node, graph))
            .collect()
    } else {
        filtered_nodes
    }
}

/// Compare two values using a comparison operator.
fn compare(left: usize, op: CompOp, right: usize) -> bool {
    match op {
        CompOp::Eq => left == right,
        CompOp::Ne => left != right,
        CompOp::Lt => left < right,
        CompOp::Le => left <= right,
        CompOp::Gt => left > right,
        CompOp::Ge => left >= right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::{
        AnnotationId, AttributeName, AttributeValue, IdAttribute, NodeType, SourceLocation,
        SourceSpan, SpannedValue,
    };
    use crate::config::Config;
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
                file_path: PathBuf::from("test.rs"),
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

    #[test]
    fn test_type_filter() {
        let config = Config::default_config();
        let req = make_annotation("req-1", "requirement", HashMap::new());
        let graph = Graph::build(vec![req.clone()], &config).unwrap();

        let filter = FilterExpr::Type(NodeType::from_str("requirement").unwrap());
        assert!(filter.matches(&req, &graph));

        let filter = FilterExpr::Type(NodeType::from_str("implementation").unwrap());
        assert!(!filter.matches(&req, &graph));
    }

    #[test]
    fn test_exists_incoming() {
        let config = Config::default_config();

        // Create a requirement and an implementation that implements it
        let req = make_annotation("req-1", "requirement", HashMap::new());
        let mut impl_attrs = HashMap::new();
        impl_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl_ann = make_annotation("impl-1", "implementation", impl_attrs);

        let graph = Graph::build(vec![req.clone(), impl_ann], &config).unwrap();

        // Test: requirement should have incoming "implements" edge
        let path = PathExpr::Incoming {
            edge_type: crate::annotation::EdgeTypeName::from_str("implements").unwrap(),
            constraint: None,
            rest: None,
        };
        let filter = FilterExpr::Exists(path);
        assert!(filter.matches(&req, &graph));
    }

    #[test]
    fn test_not_exists_incoming() {
        let config = Config::default_config();

        // Create a requirement with no implementations
        let req = make_annotation("req-1", "requirement", HashMap::new());
        let graph = Graph::build(vec![req.clone()], &config).unwrap();

        // Test: requirement should NOT have incoming "implements" edge
        let path = PathExpr::Incoming {
            edge_type: crate::annotation::EdgeTypeName::from_str("implements").unwrap(),
            constraint: None,
            rest: None,
        };
        let filter = FilterExpr::Not(Box::new(FilterExpr::Exists(path)));
        assert!(filter.matches(&req, &graph));
    }

    #[test]
    fn test_count_greater_than() {
        let config = Config::default_config();

        // Create a requirement with 2 implementations
        let req = make_annotation("req-1", "requirement", HashMap::new());
        let mut impl1_attrs = HashMap::new();
        impl1_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl1 = make_annotation("impl-1", "implementation", impl1_attrs);
        let mut impl2_attrs = HashMap::new();
        impl2_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl2 = make_annotation("impl-2", "implementation", impl2_attrs);

        let graph = Graph::build(vec![req.clone(), impl1, impl2], &config).unwrap();

        // Test: count(incoming.implements) > 1
        let path = PathExpr::Incoming {
            edge_type: crate::annotation::EdgeTypeName::from_str("implements").unwrap(),
            constraint: None,
            rest: None,
        };
        let filter = FilterExpr::Count(path, CompOp::Gt, 1);
        assert!(filter.matches(&req, &graph));

        // Test: count(incoming.implements) > 2 should fail
        let path = PathExpr::Incoming {
            edge_type: crate::annotation::EdgeTypeName::from_str("implements").unwrap(),
            constraint: None,
            rest: None,
        };
        let filter = FilterExpr::Count(path, CompOp::Gt, 2);
        assert!(!filter.matches(&req, &graph));
    }

    #[test]
    fn test_and_or_operators() {
        let config = Config::default_config();
        let req = make_annotation("req-1", "requirement", HashMap::new());
        let graph = Graph::build(vec![req.clone()], &config).unwrap();

        let type_filter = FilterExpr::Type(NodeType::from_str("requirement").unwrap());
        let path = PathExpr::Incoming {
            edge_type: crate::annotation::EdgeTypeName::from_str("implements").unwrap(),
            constraint: None,
            rest: None,
        };
        let exists_filter = FilterExpr::Exists(path);

        // Test AND: type:requirement AND exists(incoming.implements) - should fail
        let and_filter = FilterExpr::And(Box::new(type_filter.clone()), Box::new(exists_filter.clone()));
        assert!(!and_filter.matches(&req, &graph));

        // Test OR: type:requirement OR exists(incoming.implements) - should pass
        let or_filter = FilterExpr::Or(Box::new(type_filter), Box::new(exists_filter));
        assert!(or_filter.matches(&req, &graph));
    }

    #[test]
    fn test_quantifier_any() {
        let config = Config::default_config();

        // Create impl that points to requirement
        let req = make_annotation("req-1", "requirement", HashMap::new());
        let mut impl_attrs = HashMap::new();
        impl_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl_ann = make_annotation("impl-1", "implementation", impl_attrs);

        let graph = Graph::build(vec![req, impl_ann.clone()], &config).unwrap();

        // Test: outgoing.implements.any(type:requirement)
        let path = PathExpr::Outgoing {
            edge_type: crate::annotation::EdgeTypeName::from_str("implements").unwrap(),
            constraint: None,
            rest: None,
        };
        let inner_filter = FilterExpr::Type(NodeType::from_str("requirement").unwrap());
        let filter = FilterExpr::Quantifier(path, Quantifier::Any, Box::new(inner_filter));
        assert!(filter.matches(&impl_ann, &graph));
    }

    #[test]
    fn test_quantifier_all() {
        let config = Config::default_config();

        // Create impl that points to two requirements
        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let req2 = make_annotation("req-2", "requirement", HashMap::new());
        let mut impl_attrs = HashMap::new();
        impl_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement"), ("req-2", "requirement")]),
        );
        let impl_ann = make_annotation("impl-1", "implementation", impl_attrs);

        let graph = Graph::build(vec![req1, req2, impl_ann.clone()], &config).unwrap();

        // Test: outgoing.implements.all(type:requirement) - should pass
        let path = PathExpr::Outgoing {
            edge_type: crate::annotation::EdgeTypeName::from_str("implements").unwrap(),
            constraint: None,
            rest: None,
        };
        let inner_filter = FilterExpr::Type(NodeType::from_str("requirement").unwrap());
        let filter = FilterExpr::Quantifier(path, Quantifier::All, Box::new(inner_filter));
        assert!(filter.matches(&impl_ann, &graph));
    }

    #[test]
    fn test_path_with_constraint() {
        let config = Config::default_config();

        // Create requirement, implementation, and another requirement
        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let req2 = make_annotation("req-2", "requirement", HashMap::new());
        let mut impl_attrs = HashMap::new();
        impl_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl_ann = make_annotation("impl-1", "implementation", impl_attrs);

        let graph = Graph::build(vec![req1.clone(), req2, impl_ann], &config).unwrap();

        // Test: incoming.implements(type:implementation)
        let constraint = FilterExpr::Type(NodeType::from_str("implementation").unwrap());
        let path = PathExpr::Incoming {
            edge_type: crate::annotation::EdgeTypeName::from_str("implements").unwrap(),
            constraint: Some(Box::new(constraint)),
            rest: None,
        };
        let results = evaluate_path(&path, &req1, &graph);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].annotation_id().unwrap().to_string(), "impl-1");
    }

    #[test]
    fn test_multi_hop_path_incoming_outgoing() {
        // Test case: requirement <- implementation <- test
        // Path: incoming.implements.incoming.tests should find tests
        let mut edge_types = std::collections::HashMap::new();
        edge_types.insert(
            crate::annotation::EdgeTypeName::from_str("implements").unwrap(),
            crate::config::EdgeType {
                attribute: crate::annotation::AttributeName::from_str("requirements").unwrap(),
                from: crate::annotation::NodeType::from_str("implementation").unwrap(),
                to: crate::annotation::NodeType::from_str("requirement").unwrap(),
            },
        );
        edge_types.insert(
            crate::annotation::EdgeTypeName::from_str("tests").unwrap(),
            crate::config::EdgeType {
                attribute: crate::annotation::AttributeName::from_str("test_targets").unwrap(),
                from: crate::annotation::NodeType::from_str("test").unwrap(),
                to: crate::annotation::NodeType::from_str("implementation").unwrap(),
            },
        );

        let config = crate::config::Config {
            node_types: vec![
                crate::annotation::NodeType::from_str("requirement").unwrap(),
                crate::annotation::NodeType::from_str("implementation").unwrap(),
                crate::annotation::NodeType::from_str("test").unwrap(),
            ],
            edge_types,
            queries: std::collections::HashMap::new(),
        };

        // Create: test-1 -> impl-1 -> req-1
        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let mut impl_attrs = HashMap::new();
        impl_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl1 = make_annotation("impl-1", "implementation", impl_attrs);
        let mut test_attrs = HashMap::new();
        test_attrs.insert(
            AttributeName::from_str("test_targets").unwrap(),
            make_ref_attr(vec![("impl-1", "implementation")]),
        );
        let test1 = make_annotation("test-1", "test", test_attrs);

        let graph = Graph::build(vec![req1.clone(), impl1, test1], &config).unwrap();

        // Test: req-1 should reach test-1 via incoming.implements.incoming.tests
        let inner_path = PathExpr::Incoming {
            edge_type: crate::annotation::EdgeTypeName::from_str("tests").unwrap(),
            constraint: None,
            rest: None,
        };
        let path = PathExpr::Incoming {
            edge_type: crate::annotation::EdgeTypeName::from_str("implements").unwrap(),
            constraint: None,
            rest: Some(Box::new(inner_path)),
        };

        let results = evaluate_path(&path, &req1, &graph);
        assert_eq!(results.len(), 1, "Should find one test through 2-hop path");
        assert_eq!(results[0].annotation_id().unwrap().to_string(), "test-1");
    }

    #[test]
    fn test_multi_hop_path_with_constraint() {
        // Test multi-hop with constraint on intermediate node
        let config = Config::default_config();

        // Create: req-1 <- impl-1 (active) <- impl-2
        // We'll use "dependencies" attribute to create impl->impl edges for this test
        let mut edge_types = std::collections::HashMap::new();
        edge_types.insert(
            crate::annotation::EdgeTypeName::from_str("implements").unwrap(),
            crate::config::EdgeType {
                attribute: crate::annotation::AttributeName::from_str("requirements").unwrap(),
                from: crate::annotation::NodeType::from_str("implementation").unwrap(),
                to: crate::annotation::NodeType::from_str("requirement").unwrap(),
            },
        );
        edge_types.insert(
            crate::annotation::EdgeTypeName::from_str("depends_on").unwrap(),
            crate::config::EdgeType {
                attribute: crate::annotation::AttributeName::from_str("dependencies").unwrap(),
                from: crate::annotation::NodeType::from_str("implementation").unwrap(),
                to: crate::annotation::NodeType::from_str("implementation").unwrap(),
            },
        );

        let config = crate::config::Config {
            node_types: vec![
                crate::annotation::NodeType::from_str("requirement").unwrap(),
                crate::annotation::NodeType::from_str("implementation").unwrap(),
            ],
            edge_types,
            queries: std::collections::HashMap::new(),
        };

        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let mut impl1_attrs = HashMap::new();
        impl1_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl1 = make_annotation("impl-1", "implementation", impl1_attrs);
        let mut impl2_attrs = HashMap::new();
        impl2_attrs.insert(
            AttributeName::from_str("dependencies").unwrap(),
            make_ref_attr(vec![("impl-1", "implementation")]),
        );
        impl2_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl2 = make_annotation("impl-2", "implementation", impl2_attrs);

        let graph = Graph::build(vec![req1.clone(), impl1, impl2.clone()], &config).unwrap();

        // Path: incoming.implements.incoming.depends_on with constraint
        let constraint = FilterExpr::Type(crate::annotation::NodeType::from_str("implementation").unwrap());
        let inner_path = PathExpr::Incoming {
            edge_type: crate::annotation::EdgeTypeName::from_str("depends_on").unwrap(),
            constraint: Some(Box::new(constraint)),
            rest: None,
        };
        let path = PathExpr::Incoming {
            edge_type: crate::annotation::EdgeTypeName::from_str("implements").unwrap(),
            constraint: None,
            rest: Some(Box::new(inner_path)),
        };

        let results = evaluate_path(&path, &req1, &graph);
        assert_eq!(results.len(), 1, "Should find impl-2 through constrained 2-hop path");
        assert_eq!(results[0].annotation_id().unwrap().to_string(), "impl-2");
    }
}
