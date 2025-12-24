use std::collections::HashMap;
use std::path::Path;

use markdown::{to_mdast, ParseOptions};
use markdown::mdast::Node;
use markdown::unist::Position;
use regex::Regex;

use crate::annotation::{Annotation, SourceLocation};
use crate::parser::ParserError;

/// Parse a markdown file for glassware requirement annotations.
///
/// Parses the markdown to an AST and looks for glassware tags within the tree.
/// Each tag is associated with its nearest enclosing block.
pub fn parse_markdown_file(path: &Path) -> Result<Vec<Annotation>, ParserError> {
    let content = std::fs::read_to_string(path)?;

    // Parse markdown to AST
    let ast = to_mdast(&content, &ParseOptions::default())
        .map_err(|e| ParserError::ParseError {
            file: path.display().to_string(),
            message: format!("Failed to parse markdown: {:?}", e),
        })?;

    // Extract annotations from the AST
    let mut annotations = Vec::new();
    extract_annotations_from_node(&ast, path, &content, &mut annotations)?;

    Ok(annotations)
}

/// Recursively extract annotations from a markdown AST node.
fn extract_annotations_from_node(
    node: &Node,
    path: &Path,
    content: &str,
    annotations: &mut Vec<Annotation>,
) -> Result<(), ParserError> {
    // Check if this node or its children contain glassware tags
    match node {
        Node::Root(root) => {
            for child in &root.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        // Block-level elements that can contain annotations
        Node::Heading(heading) => {
            // Check all children for glassware tags
            if let Some(annotation) = find_glassware_tag_in_children(&heading.children, path, &heading.position, content)? {
                annotations.push(annotation);
            }

            // Continue recursing into children
            for child in &heading.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        Node::Paragraph(para) => {
            if let Some(annotation) = find_glassware_tag_in_children(&para.children, path, &para.position, content)? {
                annotations.push(annotation);
            }

            for child in &para.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        Node::ListItem(item) => {
            if let Some(annotation) = find_glassware_tag_in_children(&item.children, path, &item.position, content)? {
                annotations.push(annotation);
            }

            for child in &item.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        Node::List(list) => {
            for child in &list.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        Node::Blockquote(quote) => {
            for child in &quote.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        // For other node types, continue recursing if they have children
        _ => {
            // Many other node types don't need special handling
            // HTML nodes are handled as children of other nodes, not as standalone nodes
        }
    }

    Ok(())
}

/// Parse a glassware tag to extract type, id, and all attributes.
/// Returns (type, id, attributes)
fn parse_glassware_tag(tag: &str) -> Result<(String, String, HashMap<String, Vec<String>>), ParserError> {
    let attr_pattern = Regex::new(r#"(\w+)="([^"]*)""#).expect("Invalid regex pattern");

    let mut node_type = String::new();
    let mut id = String::new();
    let mut attributes = HashMap::new();

    for captures in attr_pattern.captures_iter(tag) {
        let key = captures.get(1).unwrap().as_str();
        let value = captures.get(2).unwrap().as_str();

        match key {
            "type" => node_type = value.to_string(),
            "id" => id = value.to_string(),
            _ => {
                // Split by comma to create Vec<String>
                let values: Vec<String> = value
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                attributes.insert(key.to_string(), values);
            }
        }
    }

    Ok((node_type, id, attributes))
}

/// Search for glassware tags in a list of nodes and create an annotation if found.
/// The annotation is associated with the enclosing block's position.
fn find_glassware_tag_in_children(
    children: &[Node],
    path: &Path,
    block_position: &Option<Position>,
    _content: &str,
) -> Result<Option<Annotation>, ParserError> {
    // Pattern to match glassware tags (simplified - just find the tag)
    let tag_pattern = Regex::new(r#"<glassware\s+[^>]+/>"#).expect("Invalid regex pattern");

    // Check all text and HTML nodes for glassware tags
    for child in children {
        if let Node::Text(text_node) = child {
            if let Some(tag_match) = tag_pattern.find(&text_node.value) {
                let tag = tag_match.as_str();
                let (node_type, id, attributes) = parse_glassware_tag(tag)?;

                if id.is_empty() {
                    return Err(ParserError::InvalidId {
                        file: path.display().to_string(),
                        line: text_node.position.as_ref().map(|p| p.start.line).unwrap_or(0),
                    });
                }

                // Use the enclosing block's position for the annotation
                let (start_line, end_line) = if let Some(pos) = block_position {
                    (pos.start.line, pos.end.line)
                } else {
                    // Fallback to text node position
                    let text_pos = text_node.position.as_ref().unwrap();
                    (text_pos.start.line, text_pos.start.line)
                };

                return Ok(Some(Annotation {
                    id: id.to_string(),
                    node_type: node_type.to_string(),
                    location: SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line,
                        end_line,
                        start_column: block_position.as_ref().map(|p| p.start.column - 1),
                        end_column: block_position.as_ref().map(|p| p.end.column - 1),
                    },
                    attributes,
                    requirements: Vec::new(),
                }));
            }
        }

        // Check HTML nodes for glassware tags
        if let Node::Html(html) = child {
            if let Some(tag_match) = tag_pattern.find(&html.value) {
                let tag = tag_match.as_str();
                let (node_type, id, attributes) = parse_glassware_tag(tag)?;

                // Use the enclosing block's position for the annotation
                let (start_line, end_line) = if let Some(pos) = block_position {
                    (pos.start.line, pos.end.line)
                } else {
                    // Fallback to HTML node position
                    let html_pos = html.position.as_ref().unwrap();
                    (html_pos.start.line, html_pos.start.line)
                };

                return Ok(Some(Annotation {
                    id: id.to_string(),
                    node_type: node_type.to_string(),
                    location: SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line,
                        end_line,
                        start_column: block_position.as_ref().map(|p| p.start.column - 1),
                        end_column: block_position.as_ref().map(|p| p.end.column - 1),
                    },
                    attributes,
                    requirements: Vec::new(),
                }));
            }
        }

        // Also check inline children (e.g., emphasis, strong, etc.)
        if let Node::Emphasis(emp) = child {
            if let Some(annotation) = find_glassware_tag_in_children(&emp.children, path, block_position, _content)? {
                return Ok(Some(annotation));
            }
        }
        if let Node::Strong(strong) = child {
            if let Some(annotation) = find_glassware_tag_in_children(&strong.children, path, block_position, _content)? {
                return Ok(Some(annotation));
            }
        }
    }

    Ok(None)
}
