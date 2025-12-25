use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use markdown::mdast::Node;
use markdown::unist::Position;
use markdown::{to_mdast, ParseOptions};
use regex::Regex;

use crate::annotation::{Annotation, AnnotationId, NodeType, SourceLocation};
use crate::parser::ParserError;

/// Parse a markdown file for glassware requirement annotations.
///
/// Parses the markdown to an AST and looks for glassware tags within the tree.
/// Each tag is associated with its nearest enclosing block.
pub fn parse_markdown_file(path: &Path) -> Result<Vec<Annotation>, ParserError> {
    let content = std::fs::read_to_string(path)?;

    // Parse markdown to AST
    let ast =
        to_mdast(&content, &ParseOptions::default()).map_err(|e| ParserError::ParseError {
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
            if let Some(annotation) =
                find_glassware_tag_in_children(&heading.children, path, &heading.position, content)?
            {
                annotations.push(annotation);
            }

            // Continue recursing into children
            for child in &heading.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        Node::Paragraph(para) => {
            if let Some(annotation) =
                find_glassware_tag_in_children(&para.children, path, &para.position, content)?
            {
                annotations.push(annotation);
            }

            for child in &para.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        Node::ListItem(item) => {
            if let Some(annotation) =
                find_glassware_tag_in_children(&item.children, path, &item.position, content)?
            {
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

        // Tables and their components
        Node::Table(table) => {
            for child in &table.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        Node::TableRow(row) => {
            for child in &row.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        Node::TableCell(cell) => {
            if let Some(annotation) =
                find_glassware_tag_in_children(&cell.children, path, &cell.position, content)?
            {
                annotations.push(annotation);
            }

            for child in &cell.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        // Footnote definition
        Node::FootnoteDefinition(def) => {
            if let Some(annotation) =
                find_glassware_tag_in_children(&def.children, path, &def.position, content)?
            {
                annotations.push(annotation);
            }

            for child in &def.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        // Definition (for definition lists if supported)
        Node::Definition(_) => {
            // Definition nodes don't have children in the markdown AST
            // They represent link/image reference definitions
        }

        // Code blocks - we don't parse glassware tags inside code
        Node::Code(_) => {
            // Code blocks should not contain glassware annotations
        }

        // Inline code - also skip
        Node::InlineCode(_) => {
            // Inline code should not contain glassware annotations
        }

        // Other inline elements that might contain text
        Node::Link(link) => {
            for child in &link.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        Node::Image(_) => {
            // Images don't have traversable children in this context
        }

        // Text and HTML nodes are leaf nodes, handled by parent
        Node::Text(_) | Node::Html(_) => {
            // These are handled by find_glassware_tag_in_children
        }

        // Other inline formatting
        Node::Emphasis(emp) => {
            for child in &emp.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        Node::Strong(strong) => {
            for child in &strong.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        Node::Delete(del) => {
            for child in &del.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        // Breaks and thematic breaks are leaf nodes
        Node::Break(_) | Node::ThematicBreak(_) => {}

        // Footnote reference (inline)
        Node::FootnoteReference(_) => {}

        // Image reference and link reference are inline
        Node::ImageReference(_) | Node::LinkReference(_) => {}

        // YAML/TOML frontmatter
        Node::Yaml(_) | Node::Toml(_) => {
            // Frontmatter should not contain glassware annotations
        }

        // Math nodes (if GFM or similar extension is enabled)
        Node::Math(_) | Node::InlineMath(_) => {
            // Math should not contain glassware annotations
        }

        // MdxJsxFlowElement and other MDX nodes (if MDX support is present)
        Node::MdxJsxFlowElement(elem) => {
            for child in &elem.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        Node::MdxJsxTextElement(elem) => {
            for child in &elem.children {
                extract_annotations_from_node(child, path, content, annotations)?;
            }
        }

        // MDX expression nodes
        Node::MdxFlowExpression(_) | Node::MdxTextExpression(_) => {}

        // MDX ESM
        Node::MdxjsEsm(_) => {}
    }

    Ok(())
}

/// Parse a glassware tag to extract type, id, and all attributes.
/// Returns (type, id, attributes)
fn parse_glassware_tag(
    file: &Path,
    line_num: usize,
    tag: &str,
) -> Result<(NodeType, AnnotationId, HashMap<String, Vec<String>>), ParserError> {
    let attr_pattern = Regex::new(r#"(\w+)="([^"]*)""#).expect("Invalid regex pattern");

    let mut node_type: Option<NodeType> = None;
    let mut id: Option<AnnotationId> = None;
    let mut attributes = HashMap::new();

    for captures in attr_pattern.captures_iter(tag) {
        let key = captures.get(1).unwrap().as_str();
        let value = captures.get(2).unwrap().as_str();

        match key {
            "type" => {
                node_type =
                    Some(
                        NodeType::from_str(value).map_err(|_| ParserError::InvalidType {
                            type_name: value.to_string(),
                            file: file.display().to_string(),
                            line: line_num,
                        })?,
                    )
            }
            "id" => {
                id = Some(
                    AnnotationId::from_str(value).map_err(|_| ParserError::InvalidId {
                        file: file.display().to_string(),
                        line: line_num,
                    })?,
                );
            }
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

    let id = id.ok_or_else(|| ParserError::AnnotationWithoutId {
        file: file.display().to_string(),
        line: line_num,
    })?;

    let node_type = node_type.ok_or_else(|| ParserError::MissingType {
        file: file.display().to_string(),
        line: line_num,
    })?;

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

                // Use the enclosing block's position for the annotation
                let (start_line, end_line, start_column, end_column) =
                    if let Some(pos) = block_position {
                        (
                            pos.start.line,
                            pos.end.line,
                            pos.start.column - 1,
                            pos.end.column - 1,
                        )
                    } else {
                        // Fallback to text node position
                        let text_pos = text_node.position.as_ref().unwrap();
                        (
                            text_pos.start.line,
                            text_pos.start.line,
                            text_pos.start.column - 1,
                            text_pos.end.column - 1,
                        )
                    };

                let tag_line = text_node.position.as_ref().unwrap().start.line;
                let (node_type, id, attributes) = parse_glassware_tag(path, tag_line, tag)?;

                return Ok(Some(Annotation {
                    id,
                    node_type,
                    location: SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line,
                        end_line,
                        start_column,
                        end_column,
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
                let tag_line = html.position.as_ref().unwrap().start.line;
                let (node_type, id, attributes) = parse_glassware_tag(path, tag_line, tag)?;

                // Use the enclosing block's position for the annotation
                let (start_line, end_line, start_column, end_column) =
                    if let Some(pos) = block_position {
                        (
                            pos.start.line,
                            pos.end.line,
                            pos.start.column - 1,
                            pos.end.column - 1,
                        )
                    } else {
                        // Fallback to HTML node position
                        let html_pos = html.position.as_ref().unwrap();
                        (
                            html_pos.start.line,
                            html_pos.start.line,
                            html_pos.start.column - 1,
                            html_pos.end.column - 1,
                        )
                    };

                return Ok(Some(Annotation {
                    id,
                    node_type,
                    location: SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line,
                        end_line,
                        start_column,
                        end_column,
                    },
                    attributes,
                    requirements: Vec::new(),
                }));
            }
        }

        // Also check inline children (e.g., emphasis, strong, etc.)
        if let Node::Emphasis(emp) = child {
            if let Some(annotation) =
                find_glassware_tag_in_children(&emp.children, path, block_position, _content)?
            {
                return Ok(Some(annotation));
            }
        }
        if let Node::Strong(strong) = child {
            if let Some(annotation) =
                find_glassware_tag_in_children(&strong.children, path, block_position, _content)?
            {
                return Ok(Some(annotation));
            }
        }
    }

    Ok(None)
}
