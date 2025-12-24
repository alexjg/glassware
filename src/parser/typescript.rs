use std::collections::HashMap;
use std::path::Path;

use regex::Regex;

use crate::annotation::{Annotation, SourceLocation};
use crate::parser::ParserError;

/// Parse a TypeScript file for glassware implementation annotations.
///
/// Looks for comments matching: `// glassware[type=implementation, id=..., requirements=...]`
pub fn parse_typescript_file(path: &Path) -> Result<Vec<Annotation>, ParserError> {
    let content = std::fs::read_to_string(path)?;
    let mut annotations = Vec::new();

    // Match // glassware[...] comments
    // Format: // glassware[key=value, key=value, ...]
    let comment_pattern =
        Regex::new(r"//\s*glassware\[([^\]]+)\]").expect("Invalid regex pattern");

    for (line_num, line) in content.lines().enumerate() {
        if let Some(captures) = comment_pattern.captures(line) {
            let attrs_str = captures.get(1).unwrap().as_str();
            let (node_type, id, requirements, attributes) = parse_attributes(attrs_str)?;

            if id.is_empty() {
                return Err(ParserError::InvalidId {
                    file: path.display().to_string(),
                    line: line_num + 1,
                });
            }

            annotations.push(Annotation {
                id,
                node_type,
                location: SourceLocation {
                    file_path: path.to_path_buf(),
                    start_line: line_num + 1,
                    end_line: line_num + 1,
                },
                attributes,
                requirements,
            });
        }
    }

    Ok(annotations)
}

/// Parse the attributes from a glassware annotation.
/// Returns (type, id, requirements, other_attributes)
fn parse_attributes(
    attrs_str: &str,
) -> Result<(String, String, Vec<String>, HashMap<String, String>), ParserError> {
    let mut node_type = String::new();
    let mut id = String::new();
    let mut requirements = Vec::new();
    let mut attributes = HashMap::new();

    // Split by comma, handling potential whitespace
    for part in attrs_str.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }

        // Split by = to get key and value
        if let Some((key, value)) = part.split_once('=') {
            let key = key.trim();
            let value = value.trim();

            match key {
                "type" => node_type = value.to_string(),
                "id" => id = value.to_string(),
                "requirements" => {
                    // Requirements can be a comma-separated list within the value
                    // But since we're already splitting by comma, we need to handle this differently
                    // For now, support single requirement or space-separated
                    requirements = value
                        .split_whitespace()
                        .map(|s| s.to_string())
                        .collect();
                    // If no spaces, it's a single requirement
                    if requirements.is_empty() && !value.is_empty() {
                        requirements.push(value.to_string());
                    }
                }
                _ => {
                    attributes.insert(key.to_string(), value.to_string());
                }
            }
        }
    }

    Ok((node_type, id, requirements, attributes))
}
