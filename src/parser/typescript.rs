use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};
use regex::Regex;

use crate::annotation::{Annotation, IdAttribute, NodeType, SourceLocation, SourceSpan, SpannedValue};
use crate::config::Config;
use crate::parser::ParserError;

/// Parse a TypeScript file for glassware implementation annotations.
///
/// Parses the TypeScript file to an AST and looks for glassware comments.
/// Each comment is associated with the construct it precedes.
pub fn parse_typescript_file(path: &Path, config: &Config) -> Result<Vec<Annotation>, ParserError> {
    let source_text = std::fs::read_to_string(path)?;
    let allocator = Allocator::default();

    // Determine source type based on file extension
    let source_type = if path.extension().and_then(|s| s.to_str()) == Some("tsx") {
        SourceType::tsx()
    } else {
        SourceType::ts()
    };

    // Parse the file
    let ret = Parser::new(&allocator, &source_text, source_type).parse();

    // Check for fatal parsing errors
    if !ret.errors.is_empty() {
        return Err(ParserError::ParseError {
            file: path.display().to_string(),
            message: format!("TypeScript parsing failed: {:?}", ret.errors[0]),
        });
    }

    // Extract annotations from comments and AST
    let mut annotations = Vec::new();
    extract_annotations_from_comments(&source_text, path, &ret.program, &mut annotations, config)?;

    Ok(annotations)
}

/// Represents a region that's being tracked for glassware-begin/end matching.
#[derive(Debug)]
struct Region {
    id: SpannedValue<IdAttribute>,
    node_type: NodeType,
    attributes: HashMap<String, Vec<SpannedValue<String>>>,
    start_line: usize,
    start_column: usize,
}

/// Extract annotations from TypeScript single-line comments that match the glassware pattern.
/// Supports both single-line annotations and multi-line regions with glassware-begin/end.
fn extract_annotations_from_comments(
    source_text: &str,
    path: &Path,
    program: &oxc_ast::ast::Program,
    annotations: &mut Vec<Annotation>,
    config: &Config,
) -> Result<(), ParserError> {
    let single_pattern = Regex::new(r"//\s*glassware\[([^\]]+)\]").expect("Invalid regex pattern");
    let begin_pattern =
        Regex::new(r"//\s*glassware-begin\[([^\]]+)\]").expect("Invalid regex pattern");
    let end_pattern = Regex::new(r"//\s*glassware-end\[([^\]]+)\]").expect("Invalid regex pattern");

    let mut open_regions: HashMap<IdAttribute, Region> = HashMap::new();
    let mut line_start_offset: usize = 0;

    for (line_num, line) in source_text.lines().enumerate() {
        // Check for glassware-begin
        if let Some(captures) = begin_pattern.captures(line) {
            let attrs_match = captures.get(1).unwrap();
            let attrs_str = attrs_match.as_str();
            // Calculate byte offset: line start + position within line
            let attrs_offset = line_start_offset + attrs_match.start();
            let (node_type, id, attributes) = parse_attributes(path, line_num, attrs_str, attrs_offset)?;

            // Check for duplicate ID
            if open_regions.contains_key(&id.value) {
                return Err(ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!(
                        "Duplicate glassware-begin with id '{}' at line {}",
                        id.value,
                        line_num + 1
                    ),
                });
            }

            // Get the column where the comment starts
            let start_column = line.find("//").unwrap_or(0);

            let id_key = id.value.clone();
            open_regions.insert(
                id_key,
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
            let end_attrs_match = captures.get(1).unwrap();
            let end_attrs = end_attrs_match.as_str().trim();
            let attrs_byte_offset = line_start_offset + end_attrs_match.start();

            // Parse id="value" format
            let rest = end_attrs
                .strip_prefix("id=")
                .ok_or_else(|| ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!("glassware-end at line {} missing id attribute", line_num + 1),
                })?
                .trim();
            let end_id_str = rest.trim_matches('"');

            // Calculate the span of the id value
            let trim_offset = end_attrs_match.as_str().find(end_attrs).unwrap_or(0);
            let eq_pos = end_attrs.find('=').unwrap_or(0);
            let quote_pos = end_attrs[eq_pos..].find('"').map(|p| eq_pos + p + 1).unwrap_or(eq_pos + 1);
            let id_value_offset = trim_offset + quote_pos;
            let abs_start = attrs_byte_offset + id_value_offset;
            let abs_end = abs_start + end_id_str.len();

            // Parse the end id as IdAttribute to use as lookup key
            let end_id = IdAttribute::parse(end_id_str).map_err(|e| ParserError::InvalidId {
                file: path.display().to_string(),
                line: line_num + 1,
                details: e.to_string(),
            })?;
            let end_id_spanned = SpannedValue::new(end_id.clone(), SourceSpan::new(abs_start, abs_end));

            // Find the matching begin region by ID
            if let Some(region) = open_regions.remove(&end_id) {
                let end_column =
                    line.find("//").unwrap_or(0) + line[line.find("//").unwrap_or(0)..].len();

                // Create annotation with both spans: begin marker's ID span and end marker's ID span
                annotations.push(Annotation::from_parsed(
                    vec![region.id, end_id_spanned],
                    region.node_type,
                    SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line: region.start_line + 1, // Convert to 1-indexed
                        end_line: line_num + 1,            // Convert to 1-indexed
                        start_column: region.start_column,
                        end_column: end_column,
                    },
                    region.attributes,
                    config,
                )?);
            } else {
                return Err(ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!(
                        "glassware-end[id=\"{}\"] at line {} has no matching glassware-begin",
                        end_id_str,
                        line_num + 1
                    ),
                });
            }
        }
        // Check for single-line annotation
        else if let Some(captures) = single_pattern.captures(line) {
            let attrs_match = captures.get(1).unwrap();
            let attrs_str = attrs_match.as_str();
            let attrs_offset = line_start_offset + attrs_match.start();
            let (node_type, id, attributes) = parse_attributes(path, line_num, attrs_str, attrs_offset)?;

            // Try to find the next statement/declaration after this line
            let (start_line, end_line, start_column, end_column) =
                find_next_construct_span(program, line_num, source_text, path)?;

            annotations.push(Annotation::from_parsed(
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
            )?);
        }

        // Update line start offset for next iteration (line length + newline)
        line_start_offset += line.len() + 1;
    }

    // Check for unmatched glassware-begin
    if !open_regions.is_empty() {
        let unmatched = open_regions.values().next().unwrap();
        return Err(ParserError::ParseError {
            file: path.display().to_string(),
            message: format!(
                "Unmatched glassware-begin for id '{}' at line {}",
                unmatched.id.value.to_source_string(),
                unmatched.start_line + 1
            ),
        });
    }

    Ok(())
}

/// Find the span of the construct that follows the given line.
/// Returns an error if no valid statement follows the annotation.
fn find_next_construct_span(
    program: &oxc_ast::ast::Program,
    comment_line: usize,
    source_text: &str,
    file_path: &Path,
) -> Result<(usize, usize, usize, usize), ParserError> {
    // For each statement in the program, check if it's on the line after the comment
    for stmt in &program.body {
        let span = stmt.span();
        let stmt_start_line = get_line_number(source_text, span.start as usize);

        // If this statement starts on or after the line following the comment, use its span
        if stmt_start_line >= comment_line + 1 {
            let stmt_end_line = get_line_number(source_text, span.end as usize);
            let start_column = get_column_number(source_text, span.start as usize);
            let end_column = get_column_number(source_text, span.end as usize);

            return Ok((
                stmt_start_line + 1, // Convert to 1-indexed
                stmt_end_line + 1,   // Convert to 1-indexed
                start_column,
                end_column,
            ));
        }
    }

    // If no construct found, return an error
    Err(ParserError::AnnotationWithoutStatement {
        file: file_path.display().to_string(),
        line: comment_line + 1,
    })
}

/// Get the line number (0-indexed) for a given byte offset in the source text.
fn get_line_number(source_text: &str, offset: usize) -> usize {
    source_text[..offset.min(source_text.len())]
        .chars()
        .filter(|&c| c == '\n')
        .count()
}

/// Get the column number (0-indexed) for a given byte offset in the source text.
fn get_column_number(source_text: &str, offset: usize) -> usize {
    let safe_offset = offset.min(source_text.len());
    let line_start = source_text[..safe_offset]
        .rfind('\n')
        .map(|pos| pos + 1)
        .unwrap_or(0);
    safe_offset - line_start
}

/// Parse the attributes from a glassware annotation.
/// Returns (type, id, attributes)
///
/// The format is: key="value", key="value", ...
/// Attributes are separated by ", " (comma + space).
/// Values must be quoted.
/// Example: type="implementation", id="abc123", requirements="req1,req2,req3"
///
/// `base_offset` is the byte offset in the source file where `attrs_str` starts.
fn parse_attributes(
    file: &Path,
    line_num: usize,
    attrs_str: &str,
    base_offset: usize,
) -> Result<(NodeType, SpannedValue<IdAttribute>, HashMap<String, Vec<SpannedValue<String>>>), ParserError> {
    let mut node_type: Option<NodeType> = None;
    let mut id: Option<SpannedValue<IdAttribute>> = None;
    let mut attributes: HashMap<String, Vec<SpannedValue<String>>> = HashMap::new();

    // Track position within attrs_str for calculating spans
    let mut current_pos = 0;

    // Split by ", " (comma followed by space) to separate attribute pairs
    for part in attrs_str.split(", ") {
        // Find where this part starts in the original string
        let part_start = attrs_str[current_pos..].find(part).unwrap_or(0) + current_pos;
        current_pos = part_start + part.len();

        let part = part.trim();
        if part.is_empty() {
            continue;
        }

        // Split by = to get key and value
        if let Some((key, value)) = part.split_once('=') {
            let key = key.trim();
            let value = value.trim();

            // Values must be quoted
            if !value.starts_with('"') || !value.ends_with('"') {
                return Err(ParserError::ParseError {
                    file: file.display().to_string(),
                    message: format!(
                        "Attribute '{}' at line {} must have a quoted value (e.g., {}=\"...\")",
                        key, line_num + 1, key
                    ),
                });
            }
            let value_content = &value[1..value.len() - 1]; // Remove quotes

            // Calculate the offset where the value content starts (after opening quote)
            let key_offset_in_part = part.find(key).unwrap_or(0);
            let eq_offset = part[key_offset_in_part..].find('=').unwrap_or(0) + key_offset_in_part;
            let quote_offset = part[eq_offset..].find('"').unwrap_or(0) + eq_offset;
            let value_start_in_attrs = part_start + quote_offset + 1; // +1 to skip the quote

            match key {
                "type" => {
                    node_type = NodeType::from_str(value_content)
                        .map_err(|_| ParserError::InvalidType {
                            type_name: value_content.to_string(),
                            file: file.display().to_string(),
                            line: line_num,
                        })
                        .map(Some)?
                }
                "id" => {
                    // Parse the id value as IdAttribute
                    let abs_start = base_offset + value_start_in_attrs;
                    let abs_end = abs_start + value_content.len();
                    let id_attr = IdAttribute::parse(value_content).map_err(|e| ParserError::InvalidId {
                        file: file.display().to_string(),
                        line: line_num + 1,
                        details: e.to_string(),
                    })?;
                    id = Some(SpannedValue::new(id_attr, SourceSpan::new(abs_start, abs_end)));
                }
                _ => {
                    // For all other attributes (including requirements), split by comma
                    let mut values = Vec::new();
                    let mut value_pos = 0;

                    for item in value_content.split(',') {
                        // Find where this item starts in value_content
                        let item_start = value_content[value_pos..].find(item).unwrap_or(0) + value_pos;
                        let item_trimmed = item.trim();

                        if !item_trimmed.is_empty() {
                            // Calculate absolute offset for this value
                            let abs_start = base_offset + value_start_in_attrs + item_start;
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
