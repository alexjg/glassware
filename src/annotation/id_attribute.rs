use serde::Serialize;

use super::{AnnotationId, NodeReference, NodeType};

/// The id attribute value, parsed from source.
/// Does not include the node type prefix (which is redundant with the type attribute).
///
/// # Examples
///
/// | Source | Parsed |
/// |--------|--------|
/// | `user-auth--wip` | `Wip { description: Some("user-auth") }` |
/// | `user-auth--a1b2c3d4` | `Resolved { description: Some("user-auth"), id: "a1b2c3d4" }` |
/// | `a1b2c3d4` | `Resolved { description: None, id: "a1b2c3d4" }` |
/// | `wip` | `Wip { description: None }` |
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub enum IdAttribute {
    /// An unresolved ID that needs to be wired up.
    Wip {
        /// The human-readable description (e.g., "user-auth"), if any.
        description: Option<String>,
    },
    /// A resolved ID with a known annotation ID.
    Resolved {
        /// The human-readable description (e.g., "user-auth"), if any.
        description: Option<String>,
        /// The actual annotation ID (the short hex string).
        id: AnnotationId,
    },
}

/// Error type for parsing id attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseIdAttributeError(pub String);

impl std::fmt::Display for ParseIdAttributeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Invalid id attribute: {}", self.0)
    }
}

impl std::error::Error for ParseIdAttributeError {}

impl IdAttribute {
    /// Parse an id attribute from a string.
    ///
    /// Expected formats:
    /// - `<description>--wip` -> `IdAttribute::Wip`
    /// - `<description>--<short_id>` -> `IdAttribute::Resolved`
    /// - `<short_id>` (no description) -> `IdAttribute::Resolved` with no description
    /// - `wip` (no description) -> `IdAttribute::Wip` with no description
    pub fn parse(s: &str) -> Result<Self, ParseIdAttributeError> {
        let s = s.trim();
        if s.is_empty() {
            return Err(ParseIdAttributeError("empty string".to_string()));
        }

        // Check for just "wip" with no separator
        if s.eq_ignore_ascii_case("wip") {
            return Ok(IdAttribute::Wip { description: None });
        }

        // Look for the "--" separator
        if let Some(sep_pos) = s.rfind("--") {
            let description = &s[..sep_pos];
            let id_part = &s[sep_pos + 2..];

            if id_part.is_empty() {
                return Err(ParseIdAttributeError(
                    "missing ID after '--' separator".to_string(),
                ));
            }

            let desc = if description.is_empty() {
                None
            } else {
                Some(description.to_string())
            };

            if id_part.eq_ignore_ascii_case("wip") {
                Ok(IdAttribute::Wip { description: desc })
            } else {
                Ok(IdAttribute::Resolved {
                    description: desc,
                    id: AnnotationId::from_str(id_part).map_err(|e| {
                        ParseIdAttributeError(format!("invalid annotation ID: {}", e))
                    })?,
                })
            }
        } else {
            // No separator - treat the whole thing as an ID with no description
            Ok(IdAttribute::Resolved {
                description: None,
                id: AnnotationId::from_str(s)
                    .map_err(|e| ParseIdAttributeError(format!("invalid annotation ID: {}", e)))?,
            })
        }
    }

    /// Get the description portion of this id attribute, if any.
    pub fn description(&self) -> Option<&str> {
        match self {
            IdAttribute::Wip { description } => description.as_deref(),
            IdAttribute::Resolved { description, .. } => description.as_deref(),
        }
    }

    /// Check if this is a wip id that needs resolution.
    pub fn is_wip(&self) -> bool {
        matches!(self, IdAttribute::Wip { .. })
    }

    /// Get the annotation ID if this is resolved.
    pub fn id(&self) -> Option<&AnnotationId> {
        match self {
            IdAttribute::Wip { .. } => None,
            IdAttribute::Resolved { id, .. } => Some(id),
        }
    }

    /// Combine with node type to get full NodeReference for matching.
    pub fn to_node_reference(&self, node_type: &NodeType) -> NodeReference {
        match self {
            IdAttribute::Wip { description } => NodeReference::Wip {
                node_type: node_type.clone(),
                description: description.clone(),
            },
            IdAttribute::Resolved { description, id } => NodeReference::Resolved {
                node_type: node_type.clone(),
                description: description.clone(),
                id: id.clone(),
            },
        }
    }

    /// Convert this id attribute back to its source string representation.
    pub fn to_source_string(&self) -> String {
        match self {
            IdAttribute::Wip { description } => match description {
                None => "wip".to_string(),
                Some(desc) => format!("{}--wip", desc),
            },
            IdAttribute::Resolved { description, id } => match description {
                None => id.to_string(),
                Some(desc) => format!("{}--{}", desc, id),
            },
        }
    }

    /// Resolve a wip id attribute with the given ID.
    /// If already resolved, returns a clone with the same description but new ID.
    pub fn resolve(&self, new_id: AnnotationId) -> Self {
        IdAttribute::Resolved {
            description: self.description().map(|s| s.to_string()),
            id: new_id,
        }
    }
}

use std::str::FromStr;

impl FromStr for IdAttribute {
    type Err = ParseIdAttributeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl std::fmt::Display for IdAttribute {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_source_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_wip_with_description() {
        let id = IdAttribute::parse("user-auth--wip").unwrap();
        assert!(id.is_wip());
        assert_eq!(id.description(), Some("user-auth"));
    }

    #[test]
    fn test_parse_wip_with_invalid_description() {
        let result = IdAttribute::parse("user_auth--wip");
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_wip_no_description() {
        let id = IdAttribute::parse("wip").unwrap();
        assert!(id.is_wip());
        assert_eq!(id.description(), None);
    }

    #[test]
    fn test_parse_wip_case_insensitive() {
        let id = IdAttribute::parse("user-auth--WIP").unwrap();
        assert!(id.is_wip());
        assert_eq!(id.description(), Some("user-auth"));

        let id = IdAttribute::parse("WIP").unwrap();
        assert!(id.is_wip());
        assert_eq!(id.description(), None);
    }

    #[test]
    fn test_parse_resolved_with_description() {
        let id = IdAttribute::parse("user-auth--a1b2c3d4").unwrap();
        assert!(!id.is_wip());
        assert_eq!(id.description(), Some("user-auth"));
        assert_eq!(id.id().unwrap().to_string(), "a1b2c3d4");
    }

    #[test]
    fn test_parse_resolved_no_description() {
        let id = IdAttribute::parse("a1b2c3d4").unwrap();
        assert!(!id.is_wip());
        assert_eq!(id.description(), None);
        assert_eq!(id.id().unwrap().to_string(), "a1b2c3d4");
    }

    #[test]
    fn test_to_source_string_roundtrip() {
        let inputs = vec!["user-auth--wip", "user-auth--a1b2c3d4", "a1b2c3d4", "wip"];
        for input in inputs {
            let id = IdAttribute::parse(input).unwrap();
            assert_eq!(id.to_source_string(), input);
        }
    }

    #[test]
    fn test_resolve() {
        let wip = IdAttribute::parse("user-auth--wip").unwrap();
        let resolved = wip.resolve(AnnotationId::from_str("deadbeef").unwrap());
        assert!(!resolved.is_wip());
        assert_eq!(resolved.description(), Some("user-auth"));
        assert_eq!(resolved.id().unwrap().to_string(), "deadbeef");
        assert_eq!(resolved.to_source_string(), "user-auth--deadbeef");
    }

    #[test]
    fn test_to_node_reference() {
        let node_type = NodeType::from_str("requirement").unwrap();

        let wip = IdAttribute::parse("user-auth--wip").unwrap();
        let node_ref = wip.to_node_reference(&node_type);
        assert!(node_ref.is_wip());
        assert_eq!(node_ref.prefix(), "requirement-user-auth");

        let resolved = IdAttribute::parse("user-auth--a1b2c3d4").unwrap();
        let node_ref = resolved.to_node_reference(&node_type);
        assert!(!node_ref.is_wip());
        assert_eq!(node_ref.prefix(), "requirement-user-auth");
    }

    #[test]
    fn test_to_node_reference_no_description() {
        let node_type = NodeType::from_str("requirement").unwrap();

        let id = IdAttribute::parse("a1b2c3d4").unwrap();
        let node_ref = id.to_node_reference(&node_type);
        assert_eq!(node_ref.prefix(), "requirement");
    }

    #[test]
    fn test_parse_empty_fails() {
        assert!(IdAttribute::parse("").is_err());
        assert!(IdAttribute::parse("   ").is_err());
    }

    #[test]
    fn test_parse_missing_id_fails() {
        assert!(IdAttribute::parse("description--").is_err());
    }
}
