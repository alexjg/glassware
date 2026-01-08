//! Output formatting for query results.

use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

use crate::annotation::Annotation;
use crate::cli::OutputFormat;
use crate::graph::Graph;

use super::grouping::{group_results, GroupMode, GroupedResult};
use super::{resolve_node, QueryResult, ResolvedNode};

/// JSON output structure for a single node.
#[derive(Debug, Serialize)]
struct NodeJson {
    id: String,
    #[serde(rename = "type")]
    node_type: String,
    file: String,
    line: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    attributes: HashMap<String, Vec<String>>,
}

/// JSON output structure for query results.
#[derive(Debug, Serialize)]
struct QueryJsonOutput {
    query: String,
    count: usize,
    nodes: Vec<NodeJson>,
}

/// JSON output structure for a group.
#[derive(Debug, Serialize)]
struct GroupJson {
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<NodeJson>,
    count: usize,
    nodes: Vec<NodeJson>,
}

/// JSON output structure for grouped query results.
#[derive(Debug, Serialize)]
struct GroupedQueryJsonOutput {
    query: String,
    group_by: String,
    total_count: usize,
    groups: Vec<GroupJson>,
}

/// Resolve annotations from query results, reading text from source files.
fn resolve_nodes<'a>(result: &QueryResult, graph: &'a Graph, root: &Path) -> Vec<ResolvedNode<'a>> {
    result
        .matched_refs
        .iter()
        .flat_map(|node_ref| graph.get_by_reference(node_ref))
        .map(|ann| resolve_node(ann, root))
        .collect()
}

/// Format query results according to the specified format.
pub(crate) fn format_query_results(
    result: &QueryResult,
    graph: &Graph,
    format: OutputFormat,
    root: &Path,
) -> String {
    let nodes = resolve_nodes(result, graph, root);

    match format {
        OutputFormat::Text => format_as_text(&result.query_name, &nodes),
        OutputFormat::Json => format_as_json(&result.query_name, &nodes),
    }
}

/// Format query results as an ASCII table.
fn format_as_text(query_name: &str, nodes: &[ResolvedNode]) -> String {
    if nodes.is_empty() {
        return format!("No results for query '{}'.", query_name);
    }

    // Calculate column widths
    let id_header = "ID";
    let type_header = "Type";
    let location_header = "Location";
    let text_header = "Text";

    let mut id_width = id_header.len();
    let mut type_width = type_header.len();
    let mut location_width = location_header.len();
    let mut text_width = text_header.len();

    for node in nodes {
        let ann = node.annotation;
        id_width = id_width.max(ann.id().to_string().len());
        type_width = type_width.max(ann.node_type.to_string().len());
        location_width = location_width.max(format_location(ann).len());
        if let Some(ref text) = node.text {
            // Use first line only for width calculation
            let first_line = text.lines().next().unwrap_or("");
            text_width = text_width.max(first_line.len());
        }
    }

    // Cap maximum widths
    id_width = id_width.min(30);
    type_width = type_width.min(20);
    location_width = location_width.min(40);
    text_width = text_width.min(50);

    // Build output
    let mut output = String::new();

    // Header
    output.push_str(&format!(
        "{:<id_w$}  {:<type_w$}  {:<loc_w$}  {:<text_w$}\n",
        id_header,
        type_header,
        location_header,
        text_header,
        id_w = id_width,
        type_w = type_width,
        loc_w = location_width,
        text_w = text_width,
    ));

    // Separator
    output.push_str(&format!(
        "{:-<id_w$}  {:-<type_w$}  {:-<loc_w$}  {:-<text_w$}\n",
        "",
        "",
        "",
        "",
        id_w = id_width,
        type_w = type_width,
        loc_w = location_width,
        text_w = text_width,
    ));

    // Rows
    for node in nodes {
        let ann = node.annotation;
        let id = truncate(&ann.id().to_string(), id_width);
        let node_type = truncate(&ann.node_type.to_string(), type_width);
        let location = truncate(&format_location(ann), location_width);
        // Use first line of text, truncated
        let text_display = node
            .text
            .as_ref()
            .and_then(|t| t.lines().next())
            .unwrap_or("");
        let text = truncate(text_display, text_width);

        output.push_str(&format!(
            "{:<id_w$}  {:<type_w$}  {:<loc_w$}  {:<text_w$}\n",
            id,
            node_type,
            location,
            text,
            id_w = id_width,
            type_w = type_width,
            loc_w = location_width,
            text_w = text_width,
        ));
    }

    output.push_str(&format!("\n{} result(s)", nodes.len()));

    output
}

/// Format query results as JSON.
fn format_as_json(query_name: &str, nodes: &[ResolvedNode]) -> String {
    let json_nodes: Vec<NodeJson> = nodes
        .iter()
        .map(|node| {
            let ann = node.annotation;
            NodeJson {
                id: ann.id().to_string(),
                node_type: ann.node_type.to_string(),
                file: ann.location.file_path.display().to_string(),
                line: ann.location.start_line,
                text: node.text.clone(),
                attributes: ann.attributes_as_strings(),
            }
        })
        .collect();

    let output = QueryJsonOutput {
        query: query_name.to_string(),
        count: json_nodes.len(),
        nodes: json_nodes,
    };

    serde_json::to_string_pretty(&output)
        .unwrap_or_else(|e| format!("{{\"error\": \"Failed to serialize JSON: {}\"}}", e))
}

/// Format annotation location as "file:line".
fn format_location(ann: &Annotation) -> String {
    format!(
        "{}:{}",
        ann.location.file_path.display(),
        ann.location.start_line
    )
}

/// Convert a ResolvedNode to NodeJson.
fn resolved_node_to_json(node: &ResolvedNode) -> NodeJson {
    let ann = node.annotation;
    NodeJson {
        id: ann.id().to_string(),
        node_type: ann.node_type.to_string(),
        file: ann.location.file_path.display().to_string(),
        line: ann.location.start_line,
        text: node.text.clone(),
        attributes: ann.attributes_as_strings(),
    }
}

/// Format grouped query results according to the specified format.
pub(crate) fn format_grouped_query_results(
    result: &QueryResult,
    group_by: &str,
    mode: GroupMode,
    graph: &Graph,
    format: OutputFormat,
    root: &Path,
) -> Result<String, String> {
    let grouped = group_results(
        &result.query_name,
        &result.matched_refs,
        group_by,
        graph,
        root,
        mode,
    )?;

    Ok(match format {
        OutputFormat::Text => format_grouped_as_text(&grouped, group_by),
        OutputFormat::Json => format_grouped_as_json(&grouped, group_by),
    })
}

/// Format grouped query results as text with headers for each group.
fn format_grouped_as_text(result: &GroupedResult, group_by: &str) -> String {
    let mut output = String::new();

    let total_count: usize = result.groups.iter().map(|g| g.members.len()).sum();

    if total_count == 0 {
        return format!("No results for query '{}'.", result.query_name);
    }

    output.push_str(&format!(
        "Query: {} (grouped by: {})\n\n",
        result.query_name, group_by
    ));

    for group in &result.groups {
        // Print group header
        match &group.key {
            Some(key) => {
                let key_text = key
                    .text
                    .as_ref()
                    .and_then(|t| t.lines().next())
                    .map(|s| format!(" - {}", truncate(s, 40)))
                    .unwrap_or_default();
                output.push_str(&format!(
                    "## {} ({}){}\n",
                    key.annotation.id(),
                    key.annotation.node_type,
                    key_text
                ));
            }
            None => {
                output.push_str("## (ungrouped)\n");
            }
        }

        // Print members as a table
        if !group.members.is_empty() {
            output.push_str(&format_members_table(&group.members));
        }

        output.push_str(&format!("{} member(s)\n\n", group.members.len()));
    }

    output.push_str(&format!(
        "Total: {} result(s) in {} group(s)",
        total_count,
        result.groups.len()
    ));

    output
}

/// Format group members as a simple table.
fn format_members_table(members: &[ResolvedNode]) -> String {
    let id_header = "ID";
    let type_header = "Type";
    let location_header = "Location";
    let text_header = "Text";

    let mut id_width = id_header.len();
    let mut type_width = type_header.len();
    let mut location_width = location_header.len();
    let mut text_width = text_header.len();

    for node in members {
        let ann = node.annotation;
        id_width = id_width.max(ann.id().to_string().len());
        type_width = type_width.max(ann.node_type.to_string().len());
        location_width = location_width.max(format_location(ann).len());
        if let Some(ref text) = node.text {
            let first_line = text.lines().next().unwrap_or("");
            text_width = text_width.max(first_line.len());
        }
    }

    // Cap maximum widths
    id_width = id_width.min(30);
    type_width = type_width.min(20);
    location_width = location_width.min(40);
    text_width = text_width.min(50);

    let mut output = String::new();

    // Header
    output.push_str(&format!(
        "  {:<id_w$}  {:<type_w$}  {:<loc_w$}  {:<text_w$}\n",
        id_header,
        type_header,
        location_header,
        text_header,
        id_w = id_width,
        type_w = type_width,
        loc_w = location_width,
        text_w = text_width,
    ));

    // Separator
    output.push_str(&format!(
        "  {:-<id_w$}  {:-<type_w$}  {:-<loc_w$}  {:-<text_w$}\n",
        "",
        "",
        "",
        "",
        id_w = id_width,
        type_w = type_width,
        loc_w = location_width,
        text_w = text_width,
    ));

    // Rows
    for node in members {
        let ann = node.annotation;
        let id = truncate(&ann.id().to_string(), id_width);
        let node_type = truncate(&ann.node_type.to_string(), type_width);
        let location = truncate(&format_location(ann), location_width);
        let text_display = node
            .text
            .as_ref()
            .and_then(|t| t.lines().next())
            .unwrap_or("");
        let text = truncate(text_display, text_width);

        output.push_str(&format!(
            "  {:<id_w$}  {:<type_w$}  {:<loc_w$}  {:<text_w$}\n",
            id,
            node_type,
            location,
            text,
            id_w = id_width,
            type_w = type_width,
            loc_w = location_width,
            text_w = text_width,
        ));
    }

    output
}

/// Format grouped query results as JSON.
fn format_grouped_as_json(result: &GroupedResult, group_by: &str) -> String {
    let groups: Vec<GroupJson> = result
        .groups
        .iter()
        .map(|group| GroupJson {
            key: group.key.as_ref().map(resolved_node_to_json),
            count: group.members.len(),
            nodes: group.members.iter().map(resolved_node_to_json).collect(),
        })
        .collect();

    let total_count: usize = groups.iter().map(|g| g.count).sum();

    let output = GroupedQueryJsonOutput {
        query: result.query_name.clone(),
        group_by: group_by.to_string(),
        total_count,
        groups,
    };

    serde_json::to_string_pretty(&output)
        .unwrap_or_else(|e| format!("{{\"error\": \"Failed to serialize JSON: {}\"}}", e))
}

/// Truncate a string to the specified width, adding "..." if truncated.
fn truncate(s: &str, max_width: usize) -> String {
    if s.len() <= max_width {
        s.to_string()
    } else if max_width <= 3 {
        s.chars().take(max_width).collect()
    } else {
        format!("{}...", &s[..max_width - 3])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::{
        AnnotationId, IdAttribute, NodeReference, NodeType, SourceLocation, SourceSpan,
        SpannedValue,
    };
    use std::path::PathBuf;
    use std::str::FromStr;

    fn make_annotation(id: &str, node_type: &str) -> Annotation {
        Annotation::from_parsed(
            vec![SpannedValue::new(
                IdAttribute::from_str(id).unwrap(),
                SourceSpan::new(0, 0),
            )],
            NodeType::from_str(node_type).unwrap(),
            SourceLocation {
                // Use a path that definitely won't exist
                file_path: PathBuf::from("nonexistent/fake/file.rs"),
                start_line: 10,
                end_line: 15,
                start_column: 0,
                end_column: 20,
            },
            HashMap::new(),
            &crate::config::Config::default_config(),
        )
        .unwrap()
    }

    fn make_node_ref(id: &str, node_type: &str) -> NodeReference {
        NodeReference::Resolved {
            node_type: NodeType::from_str(node_type).unwrap(),
            description: None,
            id: AnnotationId::from_str(id).unwrap(),
        }
    }

    #[test]
    fn test_empty_result_text() {
        let result = QueryResult {
            query_name: "test".to_string(),
            matched_refs: vec![],
        };

        let config = crate::config::Config::default_config();
        let graph = crate::graph::Graph::build(vec![], &config).unwrap();

        let output = format_query_results(&result, &graph, OutputFormat::Text, Path::new(""));
        assert!(output.contains("No results"));
    }

    #[test]
    fn test_single_result_text() {
        let ann = make_annotation("req-1", "requirement");
        let config = crate::config::Config::default_config();
        let graph = crate::graph::Graph::build(vec![ann], &config).unwrap();

        let result = QueryResult {
            query_name: "test".to_string(),
            matched_refs: vec![make_node_ref("req-1", "requirement")],
        };

        let output = format_query_results(&result, &graph, OutputFormat::Text, Path::new(""));
        assert!(output.contains("req-1"));
        assert!(output.contains("requirement"));
        assert!(output.contains("nonexistent/fake/file.rs:10"));
        assert!(output.contains("Text")); // Text column header
        assert!(output.contains("1 result(s)"));
    }

    #[test]
    fn test_empty_result_json() {
        let result = QueryResult {
            query_name: "test".to_string(),
            matched_refs: vec![],
        };

        let config = crate::config::Config::default_config();
        let graph = crate::graph::Graph::build(vec![], &config).unwrap();

        // Use empty path - text will be None since file doesn't exist
        let output = format_query_results(&result, &graph, OutputFormat::Json, Path::new(""));
        let parsed: serde_json::Value = serde_json::from_str(&output).unwrap();

        assert_eq!(parsed["query"], "test");
        assert_eq!(parsed["count"], 0);
        assert!(parsed["nodes"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_single_result_json() {
        let ann = make_annotation("req-1", "requirement");
        let config = crate::config::Config::default_config();
        let graph = crate::graph::Graph::build(vec![ann], &config).unwrap();

        let result = QueryResult {
            query_name: "test".to_string(),
            matched_refs: vec![make_node_ref("req-1", "requirement")],
        };

        // Use empty path - text will be None since file doesn't exist
        let output = format_query_results(&result, &graph, OutputFormat::Json, Path::new(""));
        let parsed: serde_json::Value = serde_json::from_str(&output).unwrap();

        assert_eq!(parsed["query"], "test");
        assert_eq!(parsed["count"], 1);
        assert_eq!(parsed["nodes"][0]["id"], "req-1");
        assert_eq!(parsed["nodes"][0]["type"], "requirement");
        assert_eq!(parsed["nodes"][0]["file"], "nonexistent/fake/file.rs");
        assert_eq!(parsed["nodes"][0]["line"], 10);
        // text is None because file doesn't exist, so it's omitted from JSON
        assert!(parsed["nodes"][0].get("text").is_none());
    }

    #[test]
    fn test_truncate() {
        assert_eq!(truncate("hello", 10), "hello");
        assert_eq!(truncate("hello world", 8), "hello...");
        assert_eq!(truncate("hi", 2), "hi");
        assert_eq!(truncate("hello", 3), "hel");
    }
}
