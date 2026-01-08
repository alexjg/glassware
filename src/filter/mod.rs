//! Filter expression parsing and evaluation.
//!
//! This module provides parsing and evaluation of filter expressions for querying annotations.
//!
//! # Filter Syntax
//!
//! Filter expressions support:
//! - Type predicates: `type:requirement`
//! - Existence checks: `exists(incoming.implements)`
//! - Count comparisons: `count(outgoing.tests) > 2`
//! - Boolean operators: `AND`, `OR`, `NOT`
//! - Parentheses for grouping: `(type:requirement OR type:implementation) AND exists(incoming.tests)`
//! - Path constraints: `incoming.implements(type:implementation)`
//! - Quantifiers: `outgoing.implements.any(type:requirement)`
//!
//! # Examples
//!
//! ```ignore
//! // Find unmet requirements
//! type:requirement AND NOT exists(incoming.implements)
//!
//! // Find requirements with multiple implementations
//! type:requirement AND count(incoming.implements) > 1
//!
//! // Find implementations that link to active requirements
//! type:implementation AND outgoing.implements.any(status:active)
//! ```

pub(crate) mod eval;
pub(crate) mod parser;

use crate::annotation::{Annotation, EdgeTypeName, NodeType};
use crate::graph::Graph;

pub(crate) use eval::evaluate_path;
pub(crate) use parser::{parse_filter, parse_path, ParseError};

/// A filter expression that can match annotations.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FilterExpr {
    /// Matches nodes of a specific type (e.g., `type:requirement`)
    Type(NodeType),

    /// Checks if a path exists (e.g., `exists(incoming.implements)`)
    Exists(PathExpr),

    /// Compares the count of nodes along a path (e.g., `count(outgoing.tests) > 2`)
    Count(PathExpr, CompOp, usize),

    /// Logical AND of two expressions
    And(Box<FilterExpr>, Box<FilterExpr>),

    /// Logical OR of two expressions
    Or(Box<FilterExpr>, Box<FilterExpr>),

    /// Logical NOT of an expression
    Not(Box<FilterExpr>),

    /// Quantifier over a path (e.g., `outgoing.implements.any(type:requirement)`)
    Quantifier(PathExpr, Quantifier, Box<FilterExpr>),
}

/// A path expression for traversing edges in the graph.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PathExpr {
    /// Traverse incoming edges of a specific type
    Incoming {
        /// The edge type to traverse
        edge_type: EdgeTypeName,
        /// Optional filter constraint on intermediate nodes
        constraint: Option<Box<FilterExpr>>,
        /// Optional continuation of the path
        rest: Option<Box<PathExpr>>,
    },

    /// Traverse outgoing edges of a specific type
    Outgoing {
        /// The edge type to traverse
        edge_type: EdgeTypeName,
        /// Optional filter constraint on intermediate nodes
        constraint: Option<Box<FilterExpr>>,
        /// Optional continuation of the path
        rest: Option<Box<PathExpr>>,
    },
}

/// Comparison operators for count expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompOp {
    /// Equal to (==)
    Eq,
    /// Not equal to (!=)
    Ne,
    /// Less than (<)
    Lt,
    /// Less than or equal to (<=)
    Le,
    /// Greater than (>)
    Gt,
    /// Greater than or equal to (>=)
    Ge,
}

/// Quantifiers for path expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Quantifier {
    /// At least one node along the path matches (any)
    Any,
    /// All nodes along the path match (all)
    All,
}

/// Filter a collection of annotations based on a filter expression.
///
/// Returns a vector of references to annotations that match the filter.
///
/// # Example
///
/// ```ignore
/// use glassware::filter::{parse_filter, filter_annotations};
///
/// let filter = parse_filter("type:requirement AND NOT exists(incoming.implements)")?;
/// let unmet_reqs = filter_annotations(&annotations, &filter, &graph);
/// ```
pub(crate) fn filter_annotations<'a>(
    annotations: &[&'a Annotation],
    filter: &FilterExpr,
    graph: &Graph,
) -> Vec<&'a Annotation> {
    annotations
        .iter()
        .filter(|ann| filter.matches(ann, graph))
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_create_filter_expr_variants() {
        // Test Type variant
        let type_expr = FilterExpr::Type(NodeType::from_str("requirement").unwrap());
        assert!(matches!(type_expr, FilterExpr::Type(_)));

        // Test And variant
        let and_expr = FilterExpr::And(Box::new(type_expr.clone()), Box::new(type_expr.clone()));
        assert!(matches!(and_expr, FilterExpr::And(_, _)));

        // Test Not variant
        let not_expr = FilterExpr::Not(Box::new(type_expr.clone()));
        assert!(matches!(not_expr, FilterExpr::Not(_)));
    }

    #[test]
    fn test_integration_unmet_requirements_query() {
        use crate::annotation::{
            AnnotationId, AttributeName, AttributeValue, IdAttribute, NodeReference,
            SourceLocation, SourceSpan, SpannedValue,
        };
        use crate::config::Config;
        use std::collections::HashMap;
        use std::path::PathBuf;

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

        // Create requirements and implementations
        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let req2 = make_annotation("req-2", "requirement", HashMap::new());
        let mut impl_attrs = HashMap::new();
        impl_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-2", "requirement")]),
        );
        let impl1 = make_annotation("impl-1", "implementation", impl_attrs);

        // Build graph
        let config = Config::default_config();
        let graph = Graph::build(vec![req1.clone(), req2.clone(), impl1], &config).unwrap();

        // Get the "unmet-requirements" query filter
        let unmet_filter = &config.queries["unmet-requirements"].filter;

        // Filter using the parsed filter
        let all_annotations: Vec<&Annotation> = vec![&req1, &req2];
        let unmet = filter_annotations(&all_annotations, unmet_filter, &graph);

        // Only req-1 should be unmet (req-2 has impl-1)
        assert_eq!(unmet.len(), 1);
        assert_eq!(unmet[0].id().to_string(), "req-1");
    }

    #[test]
    fn test_integration_parse_and_evaluate() {
        use crate::annotation::{
            AnnotationId, AttributeName, AttributeValue, IdAttribute, NodeReference,
            SourceLocation, SourceSpan, SpannedValue,
        };
        use crate::config::Config;
        use std::collections::HashMap;
        use std::path::PathBuf;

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

        // Create test data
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
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl2 = make_annotation("impl-2", "implementation", impl2_attrs);

        let config = Config::default_config();
        let graph = Graph::build(vec![req1.clone(), req2.clone(), impl1, impl2], &config).unwrap();

        // Test: Parse and evaluate "type:requirement AND count(incoming.implements) > 1"
        let filter_str = "type:requirement AND count(incoming.implements) > 1";
        let filter = parse_filter(filter_str).unwrap();

        let all_annotations: Vec<&Annotation> = vec![&req1, &req2];
        let results = filter_annotations(&all_annotations, &filter, &graph);

        // Only req-1 should match (has 2 implementations)
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id().to_string(), "req-1");
    }
}
