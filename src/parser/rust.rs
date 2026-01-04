use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use proc_macro2::Span;
use regex::Regex;
use syn::spanned::Spanned;

use crate::annotation::{Annotation, AnnotationId, NodeType, SourceLocation};
use crate::parser::ParserError;

/// Parse a Rust file for glassware annotations.
///
/// Parses the Rust file to an AST using syn and extracts glassware comments
/// from the gaps between items using span byte ranges.
pub fn parse_rust_file(path: &Path) -> Result<Vec<Annotation>, ParserError> {
    let source = std::fs::read_to_string(path)?;

    let file = syn::parse_file(&source).map_err(|e| ParserError::ParseError {
        file: path.display().to_string(),
        message: format!("Rust parsing failed: {}", e),
    })?;

    let mut annotations = Vec::new();
    let mut open_regions: HashMap<AnnotationId, Region> = HashMap::new();

    // Process top-level items
    process_items(
        &source,
        path,
        &file.items,
        0,
        source.len(),
        &mut annotations,
        &mut open_regions,
    )?;

    // Check for unmatched glassware-begin
    if let Some((id, region)) = open_regions.into_iter().next() {
        return Err(ParserError::ParseError {
            file: path.display().to_string(),
            message: format!(
                "Unmatched glassware-begin for id '{}' at line {}",
                id, region.start_line
            ),
        });
    }

    Ok(annotations)
}

/// Represents a region being tracked for glassware-begin/end matching.
#[derive(Debug)]
struct Region {
    id: AnnotationId,
    node_type: NodeType,
    attributes: HashMap<String, Vec<String>>,
    start_line: usize,
    start_column: usize,
}

/// Process a list of items, extracting annotations from gaps between them.
/// `end_bound` limits how far we scan for trailing content (use source.len() for top-level).
fn process_items(
    source: &str,
    path: &Path,
    items: &[syn::Item],
    mut cursor: usize,
    end_bound: usize,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<AnnotationId, Region>,
) -> Result<(), ParserError> {
    for item in items {
        let item_span = item.span();
        let item_start = item_span.byte_range().start;
        let item_end = item_span.byte_range().end;

        // Extract the gap before this item
        if cursor < item_start {
            let gap = &source[cursor..item_start];
            let gap_start_line = byte_offset_to_line(source, cursor);
            process_gap(
                gap,
                gap_start_line,
                path,
                item_span,
                annotations,
                open_regions,
            )?;
        }

        // Recursively process nested items
        process_nested_items(source, path, item, annotations, open_regions)?;

        cursor = item_end;
    }

    // Process any remaining gap after the last item (for trailing glassware-end markers).
    // IMPORTANT: Use end_bound, not source.len() - for nested containers (mod, impl, etc.)
    // we must not scan past the container's closing brace into unrelated code.
    if cursor < end_bound {
        let gap = &source[cursor..end_bound];
        let gap_start_line = byte_offset_to_line(source, cursor);
        // For trailing gap, we don't have a following item, so we can only process end markers
        process_trailing_gap(gap, gap_start_line, path, annotations, open_regions)?;
    }

    Ok(())
}

/// Process nested items within container items (impl, trait, mod, extern).
fn process_nested_items(
    source: &str,
    path: &Path,
    item: &syn::Item,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<AnnotationId, Region>,
) -> Result<(), ParserError> {
    match item {
        syn::Item::Impl(item_impl) => {
            process_impl_items(source, path, item_impl, annotations, open_regions)?;
        }
        syn::Item::Trait(item_trait) => {
            process_trait_items(source, path, item_trait, annotations, open_regions)?;
        }
        syn::Item::Mod(item_mod) => {
            if let Some((_, items)) = &item_mod.content {
                // Inline module - find the opening brace position
                let mod_span = item_mod.span();
                let brace_start = find_brace_content_start(source, mod_span.byte_range().start);
                let mod_end = mod_span.byte_range().end;
                process_items(source, path, items, brace_start, mod_end, annotations, open_regions)?;
            }
        }
        syn::Item::ForeignMod(item_foreign) => {
            process_foreign_items(source, path, item_foreign, annotations, open_regions)?;
        }
        _ => {}
    }
    Ok(())
}

/// Process items within an impl block.
fn process_impl_items(
    source: &str,
    path: &Path,
    item_impl: &syn::ItemImpl,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<AnnotationId, Region>,
) -> Result<(), ParserError> {
    let brace_start = find_brace_content_start(source, item_impl.span().byte_range().start);
    let mut cursor = brace_start;

    for impl_item in &item_impl.items {
        let item_span = impl_item.span();
        let item_start = item_span.byte_range().start;
        let item_end = item_span.byte_range().end;

        if cursor < item_start {
            let gap = &source[cursor..item_start];
            let gap_start_line = byte_offset_to_line(source, cursor);
            process_gap(
                gap,
                gap_start_line,
                path,
                item_span,
                annotations,
                open_regions,
            )?;
        }

        cursor = item_end;
    }

    Ok(())
}

/// Process items within a trait block.
fn process_trait_items(
    source: &str,
    path: &Path,
    item_trait: &syn::ItemTrait,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<AnnotationId, Region>,
) -> Result<(), ParserError> {
    let brace_start = find_brace_content_start(source, item_trait.span().byte_range().start);
    let mut cursor = brace_start;

    for trait_item in &item_trait.items {
        let item_span = trait_item.span();
        let item_start = item_span.byte_range().start;
        let item_end = item_span.byte_range().end;

        if cursor < item_start {
            let gap = &source[cursor..item_start];
            let gap_start_line = byte_offset_to_line(source, cursor);
            process_gap(
                gap,
                gap_start_line,
                path,
                item_span,
                annotations,
                open_regions,
            )?;
        }

        cursor = item_end;
    }

    Ok(())
}

/// Process items within an extern block.
fn process_foreign_items(
    source: &str,
    path: &Path,
    item_foreign: &syn::ItemForeignMod,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<AnnotationId, Region>,
) -> Result<(), ParserError> {
    let brace_start = find_brace_content_start(source, item_foreign.span().byte_range().start);
    let mut cursor = brace_start;

    for foreign_item in &item_foreign.items {
        let item_span = foreign_item.span();
        let item_start = item_span.byte_range().start;
        let item_end = item_span.byte_range().end;

        if cursor < item_start {
            let gap = &source[cursor..item_start];
            let gap_start_line = byte_offset_to_line(source, cursor);
            process_gap(
                gap,
                gap_start_line,
                path,
                item_span,
                annotations,
                open_regions,
            )?;
        }

        cursor = item_end;
    }

    Ok(())
}

/// Find the byte position just after the opening brace of a block.
fn find_brace_content_start(source: &str, start: usize) -> usize {
    if let Some(pos) = source[start..].find('{') {
        start + pos + 1
    } else {
        start
    }
}

/// Process a gap between items, looking for glassware annotations.
fn process_gap(
    gap: &str,
    gap_start_line: usize,
    path: &Path,
    following_item_span: Span,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<AnnotationId, Region>,
) -> Result<(), ParserError> {
    let single_pattern =
        Regex::new(r"//\s*glassware\[([^\]]+)\]").expect("Invalid regex pattern");
    let begin_pattern =
        Regex::new(r"//\s*glassware-begin\[([^\]]+)\]").expect("Invalid regex pattern");
    let end_pattern =
        Regex::new(r"//\s*glassware-end\[([^\]]+)\]").expect("Invalid regex pattern");
    let doc_comment_pattern =
        Regex::new(r"///\s*glassware\[|//!\s*glassware\[|///\s*glassware-begin\[|//!\s*glassware-begin\[")
            .expect("Invalid regex pattern");

    for (line_idx, line) in gap.lines().enumerate() {
        let line_num = gap_start_line + line_idx + 1; // 1-indexed

        // Check for doc comment annotations (warning)
        if doc_comment_pattern.is_match(line) {
            tracing::warn!(
                "{}:{}: glassware annotation found in doc comment - use // instead of /// or //!",
                path.display(),
                line_num
            );
            continue;
        }

        // Check for glassware-begin
        if let Some(captures) = begin_pattern.captures(line) {
            let attrs_str = captures.get(1).unwrap().as_str();
            let (node_type, id, attributes) =
                parse_quoted_attributes(path, line_num, attrs_str)?;

            if open_regions.contains_key(&id) {
                return Err(ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!(
                        "Duplicate glassware-begin with id '{}' at line {}",
                        id, line_num
                    ),
                });
            }

            let start_column = line.find("//").unwrap_or(0);

            open_regions.insert(
                id.clone(),
                Region {
                    id,
                    node_type,
                    attributes,
                    start_line: line_num,
                    start_column,
                },
            );
        }
        // Check for glassware-end
        else if let Some(captures) = end_pattern.captures(line) {
            let end_attrs = captures.get(1).unwrap().as_str();
            let end_id = parse_end_id(path, line_num, end_attrs)?;

            if let Some(region) = open_regions.remove(&end_id) {
                let end_column =
                    line.find("//").unwrap_or(0) + line[line.find("//").unwrap_or(0)..].len();

                annotations.push(Annotation {
                    id: region.id,
                    node_type: region.node_type,
                    location: SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line: region.start_line,
                        end_line: line_num,
                        start_column: region.start_column,
                        end_column,
                    },
                    attributes: region.attributes,
                });
            } else {
                return Err(ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!(
                        "glassware-end[id=\"{}\"] at line {} has no matching glassware-begin",
                        end_id, line_num
                    ),
                });
            }
        }
        // Check for single-line annotation
        else if let Some(captures) = single_pattern.captures(line) {
            let attrs_str = captures.get(1).unwrap().as_str();
            let (node_type, id, attributes) =
                parse_quoted_attributes(path, line_num, attrs_str)?;

            let location = span_to_location(following_item_span, path);

            annotations.push(Annotation {
                id,
                node_type,
                location,
                attributes,
            });
        }
    }

    Ok(())
}

/// Process trailing gap after all items (only handles end markers).
fn process_trailing_gap(
    gap: &str,
    gap_start_line: usize,
    path: &Path,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<AnnotationId, Region>,
) -> Result<(), ParserError> {
    let single_pattern =
        Regex::new(r"//\s*glassware\[([^\]]+)\]").expect("Invalid regex pattern");
    let end_pattern =
        Regex::new(r"//\s*glassware-end\[([^\]]+)\]").expect("Invalid regex pattern");

    for (line_idx, line) in gap.lines().enumerate() {
        let line_num = gap_start_line + line_idx + 1;

        // Check for glassware-end
        if let Some(captures) = end_pattern.captures(line) {
            let end_attrs = captures.get(1).unwrap().as_str();
            let end_id = parse_end_id(path, line_num, end_attrs)?;

            if let Some(region) = open_regions.remove(&end_id) {
                let end_column =
                    line.find("//").unwrap_or(0) + line[line.find("//").unwrap_or(0)..].len();

                annotations.push(Annotation {
                    id: region.id,
                    node_type: region.node_type,
                    location: SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line: region.start_line,
                        end_line: line_num,
                        start_column: region.start_column,
                        end_column,
                    },
                    attributes: region.attributes,
                });
            } else {
                return Err(ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!(
                        "glassware-end[id=\"{}\"] at line {} has no matching glassware-begin",
                        end_id, line_num
                    ),
                });
            }
        }
        // Single-line annotation without following item is an error
        else if single_pattern.is_match(line) {
            return Err(ParserError::AnnotationWithoutStatement {
                file: path.display().to_string(),
                line: line_num,
            });
        }
    }

    Ok(())
}

/// Convert a syn span to our SourceLocation format.
fn span_to_location(span: Span, path: &Path) -> SourceLocation {
    let start = span.start();
    let end = span.end();

    SourceLocation {
        file_path: path.to_path_buf(),
        start_line: start.line,
        end_line: end.line,
        start_column: start.column,
        end_column: end.column,
    }
}

/// Convert a byte offset to a line number (0-indexed).
fn byte_offset_to_line(source: &str, offset: usize) -> usize {
    source[..offset.min(source.len())]
        .chars()
        .filter(|&c| c == '\n')
        .count()
}

/// Parse the ID from a glassware-end tag.
/// Supports both `id="value"` and bare `value` formats.
fn parse_end_id(path: &Path, line_num: usize, attrs: &str) -> Result<AnnotationId, ParserError> {
    let attrs = attrs.trim();

    // Try parsing as id="value"
    if let Some(id_str) = attrs.strip_prefix("id=") {
        let id_str = id_str.trim().trim_matches('"');
        return AnnotationId::from_str(id_str).map_err(|_| ParserError::InvalidId {
            file: path.display().to_string(),
            line: line_num,
        });
    }

    // Try parsing as bare value (for backwards compatibility)
    AnnotationId::from_str(attrs.trim_matches('"')).map_err(|_| ParserError::InvalidId {
        file: path.display().to_string(),
        line: line_num,
    })
}

/// Parse quoted attributes from a glassware annotation.
/// Format: key="value", key="value", ...
fn parse_quoted_attributes(
    file: &Path,
    line_num: usize,
    attrs_str: &str,
) -> Result<(NodeType, AnnotationId, HashMap<String, Vec<String>>), ParserError> {
    let mut node_type: Option<NodeType> = None;
    let mut id: Option<AnnotationId> = None;
    let mut attributes = HashMap::new();

    // Split by ", " to separate key-value pairs
    for part in attrs_str.split(", ") {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }

        // Split by = to get key and value
        if let Some((key, value)) = part.split_once('=') {
            let key = key.trim();
            // Remove surrounding quotes from value
            let value = value.trim().trim_matches('"');

            match key {
                "type" => {
                    node_type = NodeType::from_str(value)
                        .map_err(|_| ParserError::InvalidType {
                            type_name: value.to_string(),
                            file: file.display().to_string(),
                            line: line_num,
                        })
                        .map(Some)?;
                }
                "id" => {
                    id = Some(AnnotationId::from_str(value).map_err(|_| {
                        ParserError::InvalidId {
                            file: file.display().to_string(),
                            line: line_num,
                        }
                    })?);
                }
                _ => {
                    // Split comma-separated values within quotes
                    let values: Vec<String> = value
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    attributes.insert(key.to_string(), values);
                }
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
