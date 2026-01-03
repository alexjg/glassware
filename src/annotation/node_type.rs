use std::str::FromStr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NodeType(String);

impl NodeType {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for NodeType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for NodeType {
    type Err = ParseNodeTypeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.trim().is_empty() {
            return Err(ParseNodeTypeError(
                "attempted to parse an empty string as an annotation ID".to_string(),
            ));
        }
        Ok(NodeType(s.trim().to_string()))
    }
}

#[derive(Debug)]
pub struct ParseNodeTypeError(String);

impl std::fmt::Display for ParseNodeTypeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Invalid NodeType: {}", self.0)
    }
}

impl std::error::Error for ParseNodeTypeError {}
