use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use markdown::mdast::Node;
use markdown::unist::Position;
use markdown::{to_mdast, ParseOptions};
use regex::Regex;

use crate::annotation::{
    Annotation, IdAttribute, NodeType, SourceLocation, SourceSpan, SpannedValue,
};
use crate::config::Config;
use crate::parser::ParserError;

/// Parse a markdown file for glassware requirement annotations.
///
/// Parses the markdown to an AST and looks for glassware tags within the tree.
/// Each tag is associated with its nearest enclosing block.
pub fn parse_markdown_file(path: &Path, config: &Config) -> Result<Vec<Annotation>, ParserError> {
    let content = std::fs::read_to_string(path)?;

    // Parse markdown to AST
    let ast =
        to_mdast(&content, &ParseOptions::default()).map_err(|e| ParserError::ParseError {
            file: path.display().to_string(),
            message: format!("Failed to parse markdown: {:?}", e),
        })?;

    // Extract annotations from the AST
    let mut annotations = Vec::new();
    extract_annotations_from_node(&ast, path, &content, &mut annotations, config)?;

    Ok(annotations)
}

/// Extract annotations from the root node's children, handling section-level annotations.
///
/// When a glassware tag appears alone in a paragraph immediately following a heading,
/// it annotates the entire section (from the heading to the next same-or-higher-level heading).
fn extract_annotations_from_root(
    children: &[Node],
    path: &Path,
    content: &str,
    annotations: &mut Vec<Annotation>,
    config: &Config,
) -> Result<(), ParserError> {
    let tag_pattern = Regex::new(r#"<glassware\s+[^>]+/>"#).expect("Invalid regex pattern");

    let mut i = 0;
    while i < children.len() {
        let child = &children[i];

        // Check if this is a paragraph containing only a glassware tag that follows a heading
        if let Some(section_annotation) =
            try_extract_section_annotation(children, i, path, content, config, &tag_pattern)?
        {
            annotations.push(section_annotation);
            i += 1;
            continue;
        }

        // Otherwise, process normally
        extract_annotations_from_node(child, path, content, annotations, config)?;
        i += 1;
    }

    Ok(())
}

/// Try to extract a section-level annotation from a node that follows a heading.
///
/// Returns Some(annotation) if the node at `index` is a glassware tag (either as a
/// standalone HTML node or in a paragraph) that follows a heading.
/// The annotation will span the entire section.
fn try_extract_section_annotation(
    children: &[Node],
    index: usize,
    path: &Path,
    _content: &str,
    config: &Config,
    tag_pattern: &Regex,
) -> Result<Option<Annotation>, ParserError> {
    // Must have a previous sibling that is a heading
    if index == 0 {
        return Ok(None);
    }

    let current = &children[index];
    let previous = &children[index - 1];

    // Previous sibling must be a heading
    let heading = match previous {
        Node::Heading(h) => h,
        _ => return Ok(None),
    };

    // Current node can be either:
    // 1. A standalone Html node containing the glassware tag
    // 2. A Paragraph containing only a glassware tag
    let (tag, tag_line, tag_byte_offset) = match current {
        Node::Html(html) => {
            let trimmed = html.value.trim();
            if tag_pattern.is_match(trimmed)
                && tag_pattern.find(trimmed).map(|m| m.as_str()) == Some(trimmed)
            {
                let pos = html.position.as_ref().unwrap();
                (trimmed.to_string(), pos.start.line, pos.start.offset)
            } else {
                return Ok(None);
            }
        }
        Node::Paragraph(para) => match extract_standalone_glassware_tag(para, tag_pattern)? {
            Some(info) => info,
            None => return Ok(None),
        },
        _ => return Ok(None),
    };

    // Parse the glassware tag
    let (node_type, id, attributes) = parse_glassware_tag(path, tag_line, &tag, tag_byte_offset)?;

    // Calculate section bounds: from heading start to section end
    let heading_pos = heading.position.as_ref().unwrap();
    let start_line = heading_pos.start.line;
    let start_column = heading_pos.start.column - 1;

    // Find the end of the section: next heading of same or higher level, or end of children
    let heading_level = heading.depth;
    let section_end = find_section_end(children, index + 1, heading_level);

    let (end_line, end_column) = match section_end {
        Some(end_node) => {
            let pos = get_node_position(end_node).unwrap();
            // End at the line before the next heading
            (pos.start.line - 1, 0)
        }
        None => {
            // End at the last child
            if let Some(last) = children.last() {
                let pos = get_node_position(last).unwrap();
                (pos.end.line, pos.end.column - 1)
            } else {
                (start_line, start_column)
            }
        }
    };

    Ok(Some(Annotation::from_parsed(
        vec![id],
        node_type,
        SourceLocation {
            file_path: path.to_path_buf(),
            start_line,
            end_line,
            start_column,
            end_column,
        },
        attributes,
        config,
    )?))
}

/// Extract a glassware tag from a paragraph if it's the only content.
/// Returns (tag_string, line_number, byte_offset) if found.
fn extract_standalone_glassware_tag(
    para: &markdown::mdast::Paragraph,
    tag_pattern: &Regex,
) -> Result<Option<(String, usize, usize)>, ParserError> {
    // Check if paragraph has exactly one child that is HTML or Text containing only a glassware tag
    if para.children.len() != 1 {
        return Ok(None);
    }

    let child = &para.children[0];

    match child {
        Node::Html(html) => {
            let trimmed = html.value.trim();
            if tag_pattern.is_match(trimmed)
                && tag_pattern.find(trimmed).unwrap().as_str() == trimmed
            {
                let pos = html.position.as_ref().unwrap();
                return Ok(Some((
                    trimmed.to_string(),
                    pos.start.line,
                    pos.start.offset,
                )));
            }
        }
        Node::Text(text) => {
            let trimmed = text.value.trim();
            if tag_pattern.is_match(trimmed)
                && tag_pattern.find(trimmed).unwrap().as_str() == trimmed
            {
                let pos = text.position.as_ref().unwrap();
                return Ok(Some((
                    trimmed.to_string(),
                    pos.start.line,
                    pos.start.offset,
                )));
            }
        }
        _ => {}
    }

    Ok(None)
}

/// Find the next heading of the same or higher level, starting from `start_index`.
fn find_section_end(children: &[Node], start_index: usize, heading_level: u8) -> Option<&Node> {
    for child in children.iter().skip(start_index) {
        if let Node::Heading(h) = child {
            if h.depth <= heading_level {
                return Some(child);
            }
        }
    }
    None
}

/// Get the position of a node.
fn get_node_position(node: &Node) -> Option<&Position> {
    match node {
        Node::Root(n) => n.position.as_ref(),
        Node::Heading(n) => n.position.as_ref(),
        Node::Paragraph(n) => n.position.as_ref(),
        Node::Text(n) => n.position.as_ref(),
        Node::Html(n) => n.position.as_ref(),
        Node::Code(n) => n.position.as_ref(),
        Node::List(n) => n.position.as_ref(),
        Node::ListItem(n) => n.position.as_ref(),
        Node::Blockquote(n) => n.position.as_ref(),
        Node::Table(n) => n.position.as_ref(),
        Node::TableRow(n) => n.position.as_ref(),
        Node::TableCell(n) => n.position.as_ref(),
        Node::ThematicBreak(n) => n.position.as_ref(),
        Node::Break(n) => n.position.as_ref(),
        Node::InlineCode(n) => n.position.as_ref(),
        Node::Emphasis(n) => n.position.as_ref(),
        Node::Strong(n) => n.position.as_ref(),
        Node::Delete(n) => n.position.as_ref(),
        Node::Link(n) => n.position.as_ref(),
        Node::Image(n) => n.position.as_ref(),
        Node::FootnoteDefinition(n) => n.position.as_ref(),
        Node::FootnoteReference(n) => n.position.as_ref(),
        Node::Definition(n) => n.position.as_ref(),
        Node::ImageReference(n) => n.position.as_ref(),
        Node::LinkReference(n) => n.position.as_ref(),
        Node::Yaml(n) => n.position.as_ref(),
        Node::Toml(n) => n.position.as_ref(),
        Node::Math(n) => n.position.as_ref(),
        Node::InlineMath(n) => n.position.as_ref(),
        Node::MdxJsxFlowElement(n) => n.position.as_ref(),
        Node::MdxJsxTextElement(n) => n.position.as_ref(),
        Node::MdxFlowExpression(n) => n.position.as_ref(),
        Node::MdxTextExpression(n) => n.position.as_ref(),
        Node::MdxjsEsm(n) => n.position.as_ref(),
    }
}

/// Recursively extract annotations from a markdown AST node.
fn extract_annotations_from_node(
    node: &Node,
    path: &Path,
    content: &str,
    annotations: &mut Vec<Annotation>,
    config: &Config,
) -> Result<(), ParserError> {
    // Check if this node or its children contain glassware tags
    match node {
        Node::Root(root) => {
            extract_annotations_from_root(&root.children, path, content, annotations, config)?;
        }

        // Block-level elements that can contain annotations
        Node::Heading(heading) => {
            // Check all children for glassware tags
            if let Some(annotation) = find_glassware_tag_in_children(
                &heading.children,
                path,
                &heading.position,
                content,
                config,
            )? {
                annotations.push(annotation);
            }

            // Continue recursing into children
            for child in &heading.children {
                extract_annotations_from_node(child, path, content, annotations, config)?;
            }
        }

        Node::Paragraph(para) => {
            if let Some(annotation) = find_glassware_tag_in_children(
                &para.children,
                path,
                &para.position,
                content,
                config,
            )? {
                annotations.push(annotation);
            }

            for child in &para.children {
                extract_annotations_from_node(child, path, content, annotations, config)?;
            }
        }

        Node::ListItem(item) => {
            if let Some(annotation) = find_glassware_tag_in_children(
                &item.children,
                path,
                &item.position,
                content,
                config,
            )? {
                annotations.push(annotation);
            }

            for child in &item.children {
                extract_annotations_from_node(child, path, content, annotations, config)?;
            }
        }

        Node::List(list) => {
            for child in &list.children {
                extract_annotations_from_node(child, path, content, annotations, config)?;
            }
        }

        Node::Blockquote(quote) => {
            for child in &quote.children {
                extract_annotations_from_node(child, path, content, annotations, config)?;
            }
        }

        // Tables and their components
        Node::Table(table) => {
            for child in &table.children {
                extract_annotations_from_node(child, path, content, annotations, config)?;
            }
        }

        Node::TableRow(row) => {
            for child in &row.children {
                extract_annotations_from_node(child, path, content, annotations, config)?;
            }
        }

        Node::TableCell(cell) => {
            if let Some(annotation) = find_glassware_tag_in_children(
                &cell.children,
                path,
                &cell.position,
                content,
                config,
            )? {
                annotations.push(annotation);
            }

            for child in &cell.children {
                extract_annotations_from_node(child, path, content, annotations, config)?;
            }
        }

        // Footnote definition
        Node::FootnoteDefinition(def) => {
            if let Some(annotation) =
                find_glassware_tag_in_children(&def.children, path, &def.position, content, config)?
            {
                annotations.push(annotation);
            }

            for child in &def.children {
                extract_annotations_from_node(child, path, content, annotations, config)?;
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
                extract_annotations_from_node(child, path, content, annotations, config)?;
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
                extract_annotations_from_node(child, path, content, annotations, config)?;
            }
        }

        Node::Strong(strong) => {
            for child in &strong.children {
                extract_annotations_from_node(child, path, content, annotations, config)?;
            }
        }

        Node::Delete(del) => {
            for child in &del.children {
                extract_annotations_from_node(child, path, content, annotations, config)?;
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
                extract_annotations_from_node(child, path, content, annotations, config)?;
            }
        }

        Node::MdxJsxTextElement(elem) => {
            for child in &elem.children {
                extract_annotations_from_node(child, path, content, annotations, config)?;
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
///
/// `tag_byte_offset` is the byte offset in the source file where the tag starts.
/// Returns (NodeType, id, attributes).
fn parse_glassware_tag(
    file: &Path,
    line_num: usize,
    tag: &str,
    tag_byte_offset: usize,
) -> Result<
    (
        NodeType,
        SpannedValue<IdAttribute>,
        HashMap<String, Vec<SpannedValue<String>>>,
    ),
    ParserError,
> {
    let attr_pattern = Regex::new(r#"(\w+)="([^"]*)""#).expect("Invalid regex pattern");

    let mut node_type: Option<NodeType> = None;
    let mut id: Option<SpannedValue<IdAttribute>> = None;
    let mut attributes: HashMap<String, Vec<SpannedValue<String>>> = HashMap::new();

    for captures in attr_pattern.captures_iter(tag) {
        let key = captures.get(1).unwrap().as_str();
        let value_match = captures.get(2).unwrap();
        let value = value_match.as_str();
        let value_start_in_tag = value_match.start();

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
                // Parse the id value as IdAttribute
                let abs_start = tag_byte_offset + value_start_in_tag;
                let abs_end = abs_start + value.len();
                let id_attr = IdAttribute::parse(value).map_err(|e| ParserError::InvalidId {
                    file: file.display().to_string(),
                    line: line_num,
                    details: e.to_string(),
                })?;
                id = Some(SpannedValue::new(
                    id_attr,
                    SourceSpan::new(abs_start, abs_end),
                ));
            }
            _ => {
                // Split by comma to create Vec<SpannedValue<String>>
                let mut values = Vec::new();
                let mut value_pos = 0;

                for item in value.split(',') {
                    let item_start = value[value_pos..].find(item).unwrap_or(0) + value_pos;
                    let item_trimmed = item.trim();

                    if !item_trimmed.is_empty() {
                        let abs_start = tag_byte_offset + value_start_in_tag + item_start;
                        let abs_end = abs_start + item.len();
                        values.push(SpannedValue::new(
                            item_trimmed.to_string(),
                            SourceSpan::new(abs_start, abs_end),
                        ));
                    }

                    value_pos = item_start + item.len();
                }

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
    config: &Config,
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

                let text_pos = text_node.position.as_ref().unwrap();
                let tag_line = text_pos.start.line;
                let tag_byte_offset = text_pos.start.offset + tag_match.start();
                let (node_type, id, attributes) =
                    parse_glassware_tag(path, tag_line, tag, tag_byte_offset)?;

                return Ok(Some(Annotation::from_parsed(
                    vec![id],
                    node_type,
                    SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line,
                        end_line,
                        start_column,
                        end_column,
                    },
                    attributes,
                    config,
                )?));
            }
        }

        // Check HTML nodes for glassware tags
        if let Node::Html(html) = child {
            if let Some(tag_match) = tag_pattern.find(&html.value) {
                let tag = tag_match.as_str();
                let html_pos = html.position.as_ref().unwrap();
                let tag_line = html_pos.start.line;
                let tag_byte_offset = html_pos.start.offset + tag_match.start();
                let (node_type, id, attributes) =
                    parse_glassware_tag(path, tag_line, tag, tag_byte_offset)?;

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

                return Ok(Some(Annotation::from_parsed(
                    vec![id],
                    node_type,
                    SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line,
                        end_line,
                        start_column,
                        end_column,
                    },
                    attributes,
                    config,
                )?));
            }
        }

        // Also check inline children (e.g., emphasis, strong, etc.)
        if let Node::Emphasis(emp) = child {
            if let Some(annotation) = find_glassware_tag_in_children(
                &emp.children,
                path,
                block_position,
                _content,
                config,
            )? {
                return Ok(Some(annotation));
            }
        }
        if let Node::Strong(strong) = child {
            if let Some(annotation) = find_glassware_tag_in_children(
                &strong.children,
                path,
                block_position,
                _content,
                config,
            )? {
                return Ok(Some(annotation));
            }
        }
    }

    Ok(None)
}
