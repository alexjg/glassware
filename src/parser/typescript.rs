use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};
use regex::Regex;

use crate::annotation::{Annotation, AnnotationId, NodeType, SourceLocation};
use crate::parser::ParserError;

/// Parse a TypeScript file for glassware implementation annotations.
///
/// Parses the TypeScript file to an AST and looks for glassware comments.
/// Each comment is associated with the construct it precedes.
pub fn parse_typescript_file(path: &Path) -> Result<Vec<Annotation>, ParserError> {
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
    extract_annotations_from_comments(&source_text, path, &ret.program, &mut annotations)?;

    Ok(annotations)
}

/// Represents a region that's being tracked for glassware-begin/end matching.
#[derive(Debug)]
struct Region {
    id: AnnotationId,
    node_type: NodeType,
    requirements: Vec<AnnotationId>,
    attributes: HashMap<String, Vec<String>>,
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
) -> Result<(), ParserError> {
    let single_pattern = Regex::new(r"//\s*glassware\[([^\]]+)\]").expect("Invalid regex pattern");
    let begin_pattern =
        Regex::new(r"//\s*glassware-begin\[([^\]]+)\]").expect("Invalid regex pattern");
    let end_pattern = Regex::new(r"//\s*glassware-end\[([^\]]+)\]").expect("Invalid regex pattern");

    let mut open_regions: HashMap<AnnotationId, Region> = HashMap::new();

    for (line_num, line) in source_text.lines().enumerate() {
        // Check for glassware-begin
        if let Some(captures) = begin_pattern.captures(line) {
            let attrs_str = captures.get(1).unwrap().as_str();
            let (node_type, id, requirements, attributes) =
                parse_attributes(path, line_num, attrs_str)?;

            // Check for duplicate ID
            if open_regions.contains_key(&id) {
                return Err(ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!(
                        "Duplicate glassware-begin with id '{}' at line {}",
                        id,
                        line_num + 1
                    ),
                });
            }

            // Get the column where the comment starts
            let start_column = line.find("//").unwrap_or(0);

            open_regions.insert(
                id.clone(),
                Region {
                    id,
                    node_type,
                    requirements,
                    attributes,
                    start_line: line_num,
                    start_column,
                },
            );
        }
        // Check for glassware-end
        else if let Some(captures) = end_pattern.captures(line) {
            let end_id_str = captures.get(1).unwrap().as_str();

            let end_id =
                AnnotationId::from_str(end_id_str).map_err(|_| ParserError::InvalidId {
                    file: path.display().to_string(),
                    line: line_num + 1,
                })?;

            // Find the matching begin region by ID
            if let Some(region) = open_regions.remove(&end_id) {
                let end_column =
                    line.find("//").unwrap_or(0) + line[line.find("//").unwrap_or(0)..].len();

                annotations.push(Annotation {
                    id: region.id,
                    node_type: region.node_type,
                    location: SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line: region.start_line + 1, // Convert to 1-indexed
                        end_line: line_num + 1,            // Convert to 1-indexed
                        start_column: region.start_column,
                        end_column: end_column,
                    },
                    attributes: region.attributes,
                    requirements: region.requirements,
                });
            } else {
                return Err(ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!(
                        "glassware-end[{}] at line {} has no matching glassware-begin",
                        end_id,
                        line_num + 1
                    ),
                });
            }
        }
        // Check for single-line annotation
        else if let Some(captures) = single_pattern.captures(line) {
            let attrs_str = captures.get(1).unwrap().as_str();
            let (node_type, id, requirements, attributes) =
                parse_attributes(path, line_num, attrs_str)?;

            // Try to find the next statement/declaration after this line
            let (start_line, end_line, start_column, end_column) =
                find_next_construct_span(program, line_num, source_text, path)?;

            annotations.push(Annotation {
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
                requirements,
            });
        }
    }

    // Check for unmatched glassware-begin
    if !open_regions.is_empty() {
        let unmatched = open_regions.values().next().unwrap();
        return Err(ParserError::ParseError {
            file: path.display().to_string(),
            message: format!(
                "Unmatched glassware-begin for id '{}' at line {}",
                unmatched.id,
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
/// Returns (type, id, requirements, other_attributes)
///
/// The format is: key=value, key=value, ...
/// Attributes are separated by ", " (comma + space).
/// All attribute values are split by comma into Vec<String> for consistency.
/// Example: type=implementation, id=abc123, requirements=req1,req2,req3
fn parse_attributes(
    file: &Path,
    line_num: usize,
    attrs_str: &str,
) -> Result<
    (
        NodeType,
        AnnotationId,
        Vec<AnnotationId>,
        HashMap<String, Vec<String>>,
    ),
    ParserError,
> {
    let mut node_type: Option<NodeType> = None;
    let mut id: Option<AnnotationId> = None;
    let mut requirements = Vec::new();
    let mut attributes = HashMap::new();

    // Split by ", " (comma followed by space) to separate attribute pairs
    // This allows values to contain commas (for lists like requirements)
    for part in attrs_str.split(", ") {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }

        // Split by = to get key and value
        if let Some((key, value)) = part.split_once('=') {
            let key = key.trim();
            let value = value.trim();

            match key {
                "type" => {
                    node_type = NodeType::from_str(value)
                        .map_err(|_| ParserError::InvalidType {
                            type_name: value.to_string(),
                            file: file.display().to_string(),
                            line: line_num,
                        })
                        .map(Some)?
                }
                "id" => {
                    id = Some(AnnotationId::from_str(value).map_err(|_| {
                        ParserError::InvalidId {
                            file: file.display().to_string(),
                            line: line_num,
                        }
                    })?);
                }
                "requirements" => {
                    // Requirements are comma-separated (without spaces between items)
                    // Example: requirements=req1,req2,req3
                    requirements = value
                        .split(',')
                        .map(|s| {
                            AnnotationId::from_str(s).map_err(|_| ParserError::InvalidId {
                                file: file.display().to_string(),
                                line: line_num,
                            })
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                }
                _ => {
                    // For other attributes, split by comma to create a Vec<String>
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

    Ok((node_type, id, requirements, attributes))
}
