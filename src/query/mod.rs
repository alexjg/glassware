//! Query execution for filtering and displaying annotations.
//!
//! This module provides the `query` command implementation, which executes
//! named queries defined in the configuration file.

mod grouping;
mod output;

use std::path::Path;

use thiserror::Error;

use crate::annotation::{Annotation, NodeReference};
use crate::config::Config;
use crate::graph::Graph;

pub(crate) use grouping::GroupMode;
pub(crate) use output::{format_grouped_query_results, format_query_results};

/// A resolved node with text content read from the source file.
#[derive(Debug, Clone)]
pub(crate) struct ResolvedNode<'a> {
    pub annotation: &'a Annotation,
    pub text: Option<String>,
}

/// Resolve an annotation to a ResolvedNode with text content.
pub(crate) fn resolve_node<'a>(annotation: &'a Annotation, root: &Path) -> ResolvedNode<'a> {
    ResolvedNode {
        annotation,
        text: annotation.location.read_text_from_root(root),
    }
}

/// Result of executing a query.
#[derive(Debug, Clone)]
pub(crate) struct QueryResult {
    /// Name of the query that was executed.
    pub query_name: String,
    /// NodeReferences of annotations that matched the filter.
    pub matched_refs: Vec<NodeReference>,
}

/// Errors that can occur during query execution.
#[derive(Error, Debug)]
pub(crate) enum QueryError {
    #[error("Query '{name}' not found. Available queries: {available}")]
    QueryNotFound { name: String, available: String },
}

/// Execute a named query from the configuration.
///
/// Looks up the query by name, evaluates its filter expression against all
/// annotations in the graph, and returns the matching annotation IDs.
pub(crate) fn execute_query(
    query_name: &str,
    config: &Config,
    graph: &Graph,
) -> Result<QueryResult, QueryError> {
    // Look up the query in config
    let query = config.queries.get(query_name).ok_or_else(|| {
        let available = config
            .queries
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        QueryError::QueryNotFound {
            name: query_name.to_string(),
            available,
        }
    })?;

    // Get all annotations and filter them
    let all_annotations = graph.all_annotations();
    let matched: Vec<NodeReference> = all_annotations
        .iter()
        .filter(|ann| query.filter.matches(ann, graph))
        .map(|ann| ann.node_reference())
        .collect();

    Ok(QueryResult {
        query_name: query_name.to_string(),
        matched_refs: matched,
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
    fn test_execute_query_not_found() {
        let config = Config::default_config();
        let graph = Graph::build(vec![], &config).unwrap();

        let result = execute_query("nonexistent", &config, &graph);
        assert!(result.is_err());

        let err = result.unwrap_err();
        assert!(err.to_string().contains("nonexistent"));
        assert!(err.to_string().contains("Available queries"));
    }

    #[test]
    fn test_execute_query_matches_all() {
        let config = Config::default_config();

        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let req2 = make_annotation("req-2", "requirement", HashMap::new());

        let graph = Graph::build(vec![req1, req2], &config).unwrap();

        // "unmet-requirements" query should match both requirements since neither has implementations
        let result = execute_query("unmet-requirements", &config, &graph).unwrap();

        assert_eq!(result.query_name, "unmet-requirements");
        assert_eq!(result.matched_refs.len(), 2);
    }

    #[test]
    fn test_execute_query_matches_none() {
        let config = Config::default_config();

        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let mut impl_attrs = HashMap::new();
        impl_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl1 = make_annotation("impl-1", "implementation", impl_attrs);

        let graph = Graph::build(vec![req1, impl1], &config).unwrap();

        // "unmet-requirements" query should match no requirements since req-1 has an implementation
        let result = execute_query("unmet-requirements", &config, &graph).unwrap();

        assert_eq!(result.matched_refs.len(), 0);
    }

    #[test]
    fn test_execute_query_with_type_filter() {
        let config = Config::default_config();

        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let impl1 = make_annotation("impl-1", "implementation", HashMap::new());

        let graph = Graph::build(vec![req1, impl1], &config).unwrap();

        // "impls" query filters for type:implementation
        let result = execute_query("impls", &config, &graph).unwrap();

        assert_eq!(result.matched_refs.len(), 1);
        assert_eq!(result.matched_refs[0].id().unwrap().to_string(), "impl-1");
    }

    #[test]
    fn test_execute_query_with_exists_filter() {
        let config = Config::default_config();

        let req1 = make_annotation("req-1", "requirement", HashMap::new());
        let req2 = make_annotation("req-2", "requirement", HashMap::new());
        let mut impl_attrs = HashMap::new();
        impl_attrs.insert(
            AttributeName::from_str("requirements").unwrap(),
            make_ref_attr(vec![("req-1", "requirement")]),
        );
        let impl1 = make_annotation("impl-1", "implementation", impl_attrs);

        let graph = Graph::build(vec![req1, req2, impl1], &config).unwrap();

        // "unmet-requirements" query: type:requirement AND NOT exists(incoming.implements)
        // Only req-2 should match
        let result = execute_query("unmet-requirements", &config, &graph).unwrap();

        assert_eq!(result.matched_refs.len(), 1);
        assert_eq!(result.matched_refs[0].id().unwrap().to_string(), "req-2");
    }
}
