use std::str::FromStr;

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, PartialOrd, Ord)]
pub struct AnnotationId(String);

impl std::fmt::Display for AnnotationId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for AnnotationId {
    type Err = ParseAnnotationIdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.trim().is_empty() {
            return Err(ParseAnnotationIdError(
                "attempted to parse an empty string as an annotation ID".to_string(),
            ));
        }
        Ok(AnnotationId(s.trim().to_string()))
    }
}

#[derive(Debug)]
pub struct ParseAnnotationIdError(String);

impl std::fmt::Display for ParseAnnotationIdError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Invalid AnnotationId: {}", self.0)
    }
}

impl std::error::Error for ParseAnnotationIdError {}
