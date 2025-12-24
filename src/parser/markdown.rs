use std::collections::HashMap;
use std::path::Path;

use regex::Regex;

use crate::annotation::{Annotation, SourceLocation};
use crate::parser::ParserError;

/// Parse a markdown file for glassware requirement annotations.
///
/// Looks for tags matching: `<glassware type="requirement" id="..." />`
pub fn parse_markdown_file(path: &Path) -> Result<Vec<Annotation>, ParserError> {
    let content = std::fs::read_to_string(path)?;
    let mut annotations = Vec::new();

    // Match <glassware type="requirement" id="..." /> tags
    // Attributes can appear in any order
    let tag_pattern = Regex::new(
        r#"<glassware\s+(?:type="([^"]+)"\s+id="([^"]+)"|id="([^"]+)"\s+type="([^"]+)")\s*/>"#,
    )
    .expect("Invalid regex pattern");

    for (line_num, line) in content.lines().enumerate() {
        if let Some(captures) = tag_pattern.captures(line) {
            // Handle both attribute orderings
            let (node_type, id) = if captures.get(1).is_some() {
                // type="..." id="..." order
                (
                    captures.get(1).unwrap().as_str(),
                    captures.get(2).unwrap().as_str(),
                )
            } else {
                // id="..." type="..." order
                (
                    captures.get(4).unwrap().as_str(),
                    captures.get(3).unwrap().as_str(),
                )
            };

            if id.is_empty() {
                return Err(ParserError::InvalidId {
                    file: path.display().to_string(),
                    line: line_num + 1,
                });
            }

            annotations.push(Annotation {
                id: id.to_string(),
                node_type: node_type.to_string(),
                location: SourceLocation {
                    file_path: path.to_path_buf(),
                    start_line: line_num + 1,
                    end_line: line_num + 1,
                },
                attributes: HashMap::new(),
                requirements: Vec::new(),
            });
        }
    }

    Ok(annotations)
}
