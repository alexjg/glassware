use std::str::FromStr;

use serde::Serialize;

use super::{AnnotationId, NodeType};
use crate::config::Config;

/// A reference to another annotation. May be unresolved (wip) or resolved.
/// The node_type is parsed and validated at parse time to catch typos early.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub enum NodeReference {
    /// An unresolved reference that needs to be wired up.
    Wip {
        /// The node type (validated against config).
        node_type: NodeType,
        /// The human-readable description (e.g., "user-auth"), if any.
        description: Option<String>,
    },
    /// A resolved reference with a known annotation ID.
    Resolved {
        /// The node type (validated against config).
        node_type: NodeType,
        /// The human-readable description (e.g., "user-auth"), if any.
        description: Option<String>,
        /// The actual annotation ID (the short hex string).
        id: AnnotationId,
    },
}

/// Error type for parsing node references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseNodeReferenceError {
    Empty,
    MissingIdAfterSeparator,
    InvalidAnnotationId(String),
    InvalidNodeType {
        found: String,
        valid: Vec<String>,
    },
    NoNodeTypeMatch {
        input: String,
        valid: Vec<String>,
    },
    /// A WIP reference must have a description to avoid ambiguity.
    WipWithoutDescription {
        node_type: String,
    },
}

impl std::fmt::Display for ParseNodeReferenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseNodeReferenceError::Empty => write!(f, "empty string"),
            ParseNodeReferenceError::MissingIdAfterSeparator => {
                write!(f, "missing ID after '--' separator")
            }
            ParseNodeReferenceError::InvalidAnnotationId(e) => {
                write!(f, "invalid annotation ID: {}", e)
            }
            ParseNodeReferenceError::InvalidNodeType { found, valid } => {
                write!(
                    f,
                    "invalid node type '{}'. Valid types: {}",
                    found,
                    valid.join(", ")
                )
            }
            ParseNodeReferenceError::NoNodeTypeMatch { input, valid } => {
                write!(
                    f,
                    "could not find valid node type in '{}'. Valid types: {}",
                    input,
                    valid.join(", ")
                )
            }
            ParseNodeReferenceError::WipWithoutDescription { node_type } => {
                write!(
                    f,
                    "WIP reference '{}--wip' requires a description (e.g., '{}-something--wip') to avoid ambiguity",
                    node_type, node_type
                )
            }
        }
    }
}

impl std::error::Error for ParseNodeReferenceError {}

impl NodeReference {
    /// Parse a node reference from an attribute value.
    ///
    /// This handles several formats:
    /// 1. Just an ID (e.g., "abc12345") - uses the provided target_type
    /// 2. Full NodeReference format (e.g., "requirement-login--abc12345") - parsed with type validation
    /// 3. Prefix-only format (e.g., "requirement-login") - treated as implicit WIP
    ///
    /// The presence of "--" indicates format 2. If no "--" is present, we check if the string
    /// starts with a known node type to distinguish between formats 1 and 3.
    pub fn from_attribute_value(
        s: &str,
        target_type: &NodeType,
        config: &Config,
    ) -> Result<Self, ParseNodeReferenceError> {
        let s = s.trim();
        if s.is_empty() {
            return Err(ParseNodeReferenceError::Empty);
        }

        // If it contains "--", parse as full NodeReference format
        if s.contains("--") {
            return Self::parse(s, config);
        }

        // Check if this looks like a prefix-only reference (starts with a known node type)
        // e.g., "requirement-login" or "requirement"
        for node_type in &config.node_types {
            let type_str = node_type.to_string();
            if s.eq_ignore_ascii_case(&type_str)
                || s.to_lowercase()
                    .starts_with(&format!("{}-", type_str.to_lowercase()))
            {
                // This looks like a prefix-only reference - parse it (will validate description requirement)
                return Self::parse(s, config);
            }
        }

        // Otherwise, treat as just an ID (or "wip")
        if s.eq_ignore_ascii_case("wip") {
            // "wip" without description should fail
            return Err(ParseNodeReferenceError::WipWithoutDescription {
                node_type: target_type.to_string(),
            });
        } else {
            Ok(NodeReference::Resolved {
                node_type: target_type.clone(),
                description: None,
                id: AnnotationId::from_str(s)
                    .map_err(|e| ParseNodeReferenceError::InvalidAnnotationId(e.to_string()))?,
            })
        }
    }

    /// Parse a node reference from a string, validating the node type against config.
    ///
    /// Expected formats:
    /// - `<node_type>-<description>--wip` -> `NodeReference::Wip`
    /// - `<node_type>-<description>--<short_id>` -> `NodeReference::Resolved`
    /// - `<node_type>--<short_id>` (no description) -> `NodeReference::Resolved`
    /// - `<node_type>-<description>` (prefix only, implicit WIP) -> `NodeReference::Wip`
    ///
    /// WIP references (explicit or implicit) require a description to avoid ambiguity.
    /// The node type is validated against the config's node_types.
    pub fn parse(s: &str, config: &Config) -> Result<Self, ParseNodeReferenceError> {
        let s = s.trim();
        if s.is_empty() {
            return Err(ParseNodeReferenceError::Empty);
        }

        // Look for the "--" separator
        if let Some(sep_pos) = s.rfind("--") {
            let prefix = &s[..sep_pos];
            let id_part = &s[sep_pos + 2..];

            if id_part.is_empty() {
                return Err(ParseNodeReferenceError::MissingIdAfterSeparator);
            }

            // Try to match the prefix against known node types
            // The prefix format is either "<node_type>" or "<node_type>-<description>"
            let (node_type, description) = Self::parse_prefix(prefix, config)?;

            // Parse the ID part
            if id_part.eq_ignore_ascii_case("wip") {
                // WIP references require a description to avoid ambiguity
                if description.is_none() {
                    return Err(ParseNodeReferenceError::WipWithoutDescription {
                        node_type: node_type.to_string(),
                    });
                }
                Ok(NodeReference::Wip {
                    node_type,
                    description,
                })
            } else {
                Ok(NodeReference::Resolved {
                    node_type,
                    description,
                    id: AnnotationId::from_str(id_part)
                        .map_err(|e| ParseNodeReferenceError::InvalidAnnotationId(e.to_string()))?,
                })
            }
        } else {
            // No "--" separator - treat as prefix-only (implicit WIP)
            let (node_type, description) = Self::parse_prefix(s, config)?;

            // WIP references require a description to avoid ambiguity
            if description.is_none() {
                return Err(ParseNodeReferenceError::WipWithoutDescription {
                    node_type: node_type.to_string(),
                });
            }

            Ok(NodeReference::Wip {
                node_type,
                description,
            })
        }
    }

    /// Parse the prefix to extract node type and description.
    /// The prefix format is either "<node_type>" or "<node_type>-<description>".
    fn parse_prefix(
        prefix: &str,
        config: &Config,
    ) -> Result<(NodeType, Option<String>), ParseNodeReferenceError> {
        let valid_types: Vec<String> = config.node_types.iter().map(|t| t.to_string()).collect();

        // Try to find a matching node type at the start of the prefix
        for node_type in &config.node_types {
            let type_str = node_type.to_string();

            if prefix.eq_ignore_ascii_case(&type_str) {
                // Exact match - no description
                return Ok((node_type.clone(), None));
            }

            // Check if prefix starts with "<type>-"
            let type_prefix = format!("{}-", type_str);
            if prefix.len() > type_prefix.len()
                && prefix[..type_prefix.len()].eq_ignore_ascii_case(&type_prefix)
            {
                let description = prefix[type_prefix.len()..].to_string();
                return Ok((node_type.clone(), Some(description)));
            }
        }

        Err(ParseNodeReferenceError::NoNodeTypeMatch {
            input: prefix.to_string(),
            valid: valid_types,
        })
    }

    /// Reconstruct the prefix (node_type + description) for display.
    pub fn prefix(&self) -> String {
        let (node_type, description) = match self {
            NodeReference::Wip {
                node_type,
                description,
            } => (node_type, description),
            NodeReference::Resolved {
                node_type,
                description,
                ..
            } => (node_type, description),
        };
        match description {
            None => node_type.to_string(),
            Some(desc) => format!("{}-{}", node_type, desc),
        }
    }

    /// Get the node type of this reference.
    pub fn node_type(&self) -> &NodeType {
        match self {
            NodeReference::Wip { node_type, .. } => node_type,
            NodeReference::Resolved { node_type, .. } => node_type,
        }
    }

    /// Get the description of this reference, if any.
    pub fn description(&self) -> Option<&str> {
        match self {
            NodeReference::Wip { description, .. } => description.as_deref(),
            NodeReference::Resolved { description, .. } => description.as_deref(),
        }
    }

    /// Check if this is a wip reference that needs resolution.
    pub fn is_wip(&self) -> bool {
        matches!(self, NodeReference::Wip { .. })
    }

    /// Get the annotation ID if this is a resolved reference.
    pub fn id(&self) -> Option<&AnnotationId> {
        match self {
            NodeReference::Wip { .. } => None,
            NodeReference::Resolved { id, .. } => Some(id),
        }
    }

    /// Check if two NodeReferences match.
    /// - Resolved references match by AnnotationId (description is just descriptive)
    /// - WIP references match by node_type + description (case-insensitive on description)
    /// - WIP never matches Resolved (use `matches_prefix()` for prefix-based matching)
    pub fn matches(&self, other: &NodeReference) -> bool {
        match (self, other) {
            (NodeReference::Resolved { id: id1, .. }, NodeReference::Resolved { id: id2, .. }) => {
                id1 == id2
            }
            (
                NodeReference::Wip {
                    node_type: t1,
                    description: d1,
                },
                NodeReference::Wip {
                    node_type: t2,
                    description: d2,
                },
            ) => {
                t1 == t2
                    && match (d1, d2) {
                        (None, None) => true,
                        (Some(s1), Some(s2)) => s1.eq_ignore_ascii_case(s2),
                        _ => false,
                    }
            }
            _ => false, // WIP never matches Resolved
        }
    }

    /// Check if two NodeReferences have the same prefix (node_type + description).
    ///
    /// Unlike `matches()`, this compares by prefix regardless of WIP/Resolved status.
    /// This is useful for wire-up where we need to find any annotation with a matching
    /// prefix, whether it's already resolved or still WIP.
    ///
    /// - node_type must match exactly
    /// - description must match case-insensitively (or both be None)
    pub fn matches_prefix(&self, other: &NodeReference) -> bool {
        if self.node_type() != other.node_type() {
            return false;
        }

        match (self.description(), other.description()) {
            (None, None) => true,
            (Some(d1), Some(d2)) => d1.eq_ignore_ascii_case(d2),
            _ => false,
        }
    }

    /// Convert this reference back to its source string representation.
    pub fn to_source_string(&self) -> String {
        match self {
            NodeReference::Wip {
                node_type,
                description,
            } => match description {
                None => format!("{}--wip", node_type),
                Some(desc) => format!("{}-{}--wip", node_type, desc),
            },
            NodeReference::Resolved {
                node_type,
                description,
                id,
            } => match description {
                None => format!("{}--{}", node_type, id),
                Some(desc) => format!("{}-{}--{}", node_type, desc, id),
            },
        }
    }

    /// Resolve a wip reference with the given ID.
    /// If already resolved, returns a clone with the same node_type and description but new ID.
    pub fn resolve(&self, new_id: AnnotationId) -> Self {
        NodeReference::Resolved {
            node_type: self.node_type().clone(),
            description: self.description().map(|s| s.to_string()),
            id: new_id,
        }
    }
}

impl std::fmt::Display for NodeReference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_source_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> Config {
        Config::default_config()
    }

    #[test]
    fn test_parse_implicit_wip() {
        let config = test_config();
        let r = NodeReference::parse("requirement-login", &config).unwrap();
        assert!(r.is_wip());
        assert_eq!(r.node_type().to_string(), "requirement");
        assert_eq!(r.description(), Some("login"));
        assert_eq!(r.prefix(), "requirement-login");
    }

    #[test]
    fn test_parse_wip_with_description() {
        let config = test_config();
        let r = NodeReference::parse("requirement-login--wip", &config).unwrap();
        assert!(r.is_wip());
        assert_eq!(r.node_type().to_string(), "requirement");
        assert_eq!(r.description(), Some("login"));
        assert_eq!(r.prefix(), "requirement-login");
    }

    #[test]
    fn test_parse_wip_no_description_fails() {
        let config = test_config();
        // WIP references require a description to avoid ambiguity
        let result = NodeReference::parse("requirement--wip", &config);
        assert!(result.is_err());
        match result.unwrap_err() {
            ParseNodeReferenceError::WipWithoutDescription { node_type } => {
                assert_eq!(node_type, "requirement");
            }
            e => panic!("Expected WipWithoutDescription error, got: {:?}", e),
        }
    }

    #[test]
    fn test_parse_wip_case_insensitive() {
        let config = test_config();
        let r = NodeReference::parse("Requirement-Login--WIP", &config).unwrap();
        assert!(r.is_wip());
        assert_eq!(r.description(), Some("Login")); // description case is preserved
    }

    #[test]
    fn test_parse_resolved_with_description() {
        let config = test_config();
        let r = NodeReference::parse("requirement-login--a1b2c3d4", &config).unwrap();
        assert!(!r.is_wip());
        assert_eq!(r.node_type().to_string(), "requirement");
        assert_eq!(r.description(), Some("login"));
        assert_eq!(r.id().unwrap().to_string(), "a1b2c3d4");
    }

    #[test]
    fn test_parse_resolved_no_description() {
        let config = test_config();
        let r = NodeReference::parse("requirement--a1b2c3d4", &config).unwrap();
        assert!(!r.is_wip());
        assert_eq!(r.node_type().to_string(), "requirement");
        assert_eq!(r.description(), None);
        assert_eq!(r.id().unwrap().to_string(), "a1b2c3d4");
    }

    #[test]
    fn test_invalid_description() {
        let values = vec!["requirement-lo_gin--wip", "requirement-log_in--a1b2c3d4"];
        let config = test_config();
        for value in values {
            let result = NodeReference::parse(value, &config);
            assert!(result.is_err());
        }
    }

    #[test]
    fn test_parse_invalid_node_type() {
        let config = test_config();
        let result = NodeReference::parse("invalid-type-login--wip", &config);
        assert!(result.is_err());
        match result.unwrap_err() {
            ParseNodeReferenceError::NoNodeTypeMatch { input, valid } => {
                assert_eq!(input, "invalid-type-login");
                assert!(valid.contains(&"requirement".to_string()));
            }
            _ => panic!("Expected NoNodeTypeMatch error"),
        }
    }

    #[test]
    fn test_to_source_string_roundtrip() {
        let config = test_config();
        let inputs = vec![
            "requirement-login--wip",
            "requirement-login--a1b2c3d4",
            "requirement--a1b2c3d4", // No description allowed for resolved, not for WIP
            "implementation-auth--wip",
        ];
        for input in inputs {
            let r = NodeReference::parse(input, &config).unwrap();
            assert_eq!(r.to_source_string(), input);
        }
    }

    #[test]
    fn test_resolve() {
        let config = test_config();
        let wip = NodeReference::parse("requirement-login--wip", &config).unwrap();
        let resolved = wip.resolve(AnnotationId::from_str("deadbeef").unwrap());
        assert!(!resolved.is_wip());
        assert_eq!(resolved.node_type().to_string(), "requirement");
        assert_eq!(resolved.description(), Some("login"));
        assert_eq!(resolved.id().unwrap().to_string(), "deadbeef");
        assert_eq!(resolved.to_source_string(), "requirement-login--deadbeef");
    }

    #[test]
    fn test_matches_resolved() {
        let config = test_config();
        let r1 = NodeReference::parse("requirement-login--a1b2c3d4", &config).unwrap();
        let r2 = NodeReference::parse("requirement-different--a1b2c3d4", &config).unwrap();
        let r3 = NodeReference::parse("requirement-login--deadbeef", &config).unwrap();

        // Same ID matches regardless of description
        assert!(r1.matches(&r2));
        // Different ID doesn't match
        assert!(!r1.matches(&r3));
    }

    #[test]
    fn test_matches_wip() {
        let config = test_config();
        let w1 = NodeReference::parse("requirement-login--wip", &config).unwrap();
        let w2 = NodeReference::parse("requirement-LOGIN--wip", &config).unwrap(); // case insensitive
        let w3 = NodeReference::parse("requirement-other--wip", &config).unwrap();
        let w4 = NodeReference::parse("implementation-login--wip", &config).unwrap();

        // Same type and description (case insensitive) matches
        assert!(w1.matches(&w2));
        // Different description doesn't match
        assert!(!w1.matches(&w3));
        // Different type doesn't match
        assert!(!w1.matches(&w4));
    }

    #[test]
    fn test_matches_wip_vs_resolved() {
        let config = test_config();
        let wip = NodeReference::parse("requirement-login--wip", &config).unwrap();
        let resolved = NodeReference::parse("requirement-login--a1b2c3d4", &config).unwrap();

        // WIP never matches Resolved
        assert!(!wip.matches(&resolved));
        assert!(!resolved.matches(&wip));
    }

    #[test]
    fn test_parse_empty_fails() {
        let config = test_config();
        assert!(NodeReference::parse("", &config).is_err());
        assert!(NodeReference::parse("   ", &config).is_err());
    }

    #[test]
    fn test_parse_prefix_only_as_wip() {
        let config = test_config();

        // Prefix-only with description parses as implicit WIP
        let r = NodeReference::parse("requirement-login", &config).unwrap();
        assert!(r.is_wip());
        assert_eq!(r.node_type().to_string(), "requirement");
        assert_eq!(r.description(), Some("login"));
        assert_eq!(r.prefix(), "requirement-login");

        // Prefix-only without description fails (just node type)
        let result = NodeReference::parse("requirement", &config);
        assert!(result.is_err());
        match result.unwrap_err() {
            ParseNodeReferenceError::WipWithoutDescription { node_type } => {
                assert_eq!(node_type, "requirement");
            }
            e => panic!("Expected WipWithoutDescription error, got: {:?}", e),
        }
    }

    #[test]
    fn test_parse_missing_id_fails() {
        let config = test_config();
        assert!(NodeReference::parse("requirement-login--", &config).is_err());
    }
}
