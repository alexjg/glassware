use std::str::FromStr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AttributeName(String);

impl AttributeName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for AttributeName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for AttributeName {
    type Err = ParseAttributeNameError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();

        if trimmed.is_empty() {
            return Err(ParseAttributeNameError(
                "attribute name cannot be empty".to_string(),
            ));
        }

        // Validate it's a valid identifier (alphanumeric + underscore, starting with letter/underscore)
        let mut chars = trimmed.chars();
        let first = chars.next().unwrap();

        if !first.is_alphabetic() && first != '_' {
            return Err(ParseAttributeNameError(format!(
                "attribute name '{}' must start with a letter or underscore",
                trimmed
            )));
        }

        if !chars.all(|c| c.is_alphanumeric() || c == '_') {
            return Err(ParseAttributeNameError(format!(
                "attribute name '{}' must contain only alphanumeric characters and underscores",
                trimmed
            )));
        }

        Ok(AttributeName(trimmed.to_string()))
    }
}

#[derive(Debug)]
pub struct ParseAttributeNameError(String);

impl std::fmt::Display for ParseAttributeNameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Invalid AttributeName: {}", self.0)
    }
}

impl std::error::Error for ParseAttributeNameError {}
