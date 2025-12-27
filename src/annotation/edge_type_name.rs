use std::str::FromStr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EdgeTypeName(String);

impl EdgeTypeName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for EdgeTypeName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for EdgeTypeName {
    type Err = ParseEdgeTypeNameError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();

        if trimmed.is_empty() {
            return Err(ParseEdgeTypeNameError(
                "edge type name cannot be empty".to_string(),
            ));
        }

        // Validate it's a valid identifier (alphanumeric + underscore, starting with letter/underscore)
        let mut chars = trimmed.chars();
        let first = chars.next().unwrap();

        if !first.is_alphabetic() && first != '_' {
            return Err(ParseEdgeTypeNameError(format!(
                "edge type name '{}' must start with a letter or underscore",
                trimmed
            )));
        }

        if !chars.all(|c| c.is_alphanumeric() || c == '_') {
            return Err(ParseEdgeTypeNameError(format!(
                "edge type name '{}' must contain only alphanumeric characters and underscores",
                trimmed
            )));
        }

        Ok(EdgeTypeName(trimmed.to_string()))
    }
}

#[derive(Debug)]
pub struct ParseEdgeTypeNameError(String);

impl std::fmt::Display for ParseEdgeTypeNameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Invalid EdgeTypeName: {}", self.0)
    }
}

impl std::error::Error for ParseEdgeTypeNameError {}
