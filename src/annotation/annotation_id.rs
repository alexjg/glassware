use std::str::FromStr;

use rand::Rng;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, PartialOrd, Ord)]
pub struct AnnotationId(String);

/// Generate a new random 8-character hexadecimal annotation ID.
///
/// Uses a cryptographically secure random source to generate 32 bits of entropy,
/// formatted as an 8-character lowercase hexadecimal string.
///
/// # Examples
///
/// ```
/// let id = generate_short_id();
/// assert_eq!(id.to_string().len(), 8);
/// ```
pub fn generate_short_id() -> AnnotationId {
    let mut rng = rand::thread_rng();
    let value: u32 = rng.gen();
    AnnotationId(format!("{:08x}", value))
}

impl std::fmt::Display for AnnotationId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for AnnotationId {
    type Err = ParseAnnotationIdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err(ParseAnnotationIdError(
                "attempted to parse an empty string as an annotation ID".to_string(),
            ));
        }
        // Validate that the ID only contains valid characters: alphanumeric, hyphen, underscore
        if !trimmed
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        {
            return Err(ParseAnnotationIdError(format!(
                "annotation ID '{}' contains invalid characters (only alphanumeric, hyphen, and underscore allowed)",
                trimmed
            )));
        }
        Ok(AnnotationId(trimmed.to_string()))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn test_generate_short_id_length() {
        let id = generate_short_id();
        assert_eq!(
            id.to_string().len(),
            8,
            "Generated ID should be 8 characters"
        );
    }

    #[test]
    fn test_generate_short_id_is_hex() {
        let id = generate_short_id();
        let id_str = id.to_string();
        assert!(
            id_str.chars().all(|c| c.is_ascii_hexdigit()),
            "Generated ID should only contain hex characters: {}",
            id_str
        );
    }

    #[test]
    fn test_generate_short_id_is_lowercase() {
        // Generate several IDs to ensure lowercase
        for _ in 0..10 {
            let id = generate_short_id();
            let id_str = id.to_string();
            assert_eq!(
                id_str,
                id_str.to_lowercase(),
                "Generated ID should be lowercase"
            );
        }
    }

    #[test]
    fn test_generate_short_id_is_valid_annotation_id() {
        let id = generate_short_id();
        // Should be able to parse the generated ID back
        let parsed = AnnotationId::from_str(&id.to_string());
        assert!(
            parsed.is_ok(),
            "Generated ID should be a valid AnnotationId"
        );
        assert_eq!(parsed.unwrap(), id);
    }

    #[test]
    fn test_generate_short_id_uniqueness() {
        // Generate many IDs and check they're all unique
        // With 32 bits of entropy, collisions in 1000 IDs are extremely unlikely
        let mut ids: HashSet<String> = HashSet::new();
        for _ in 0..1000 {
            let id = generate_short_id();
            ids.insert(id.to_string());
        }
        assert_eq!(ids.len(), 1000, "All 1000 generated IDs should be unique");
    }

    #[test]
    fn test_parse_annotation_id_valid() {
        let valid_ids = vec!["abc12345", "A1B2C3D4", "12345678", "abcdefgH", "abcd-ef_1"];
        for id_str in valid_ids {
            let parsed = AnnotationId::from_str(id_str);
            assert!(
                parsed.is_ok(),
                "Valid annotation ID '{}' should parse successfully",
                id_str
            );
            assert_eq!(parsed.unwrap().to_string(), id_str);
        }
    }

    #[test]
    fn test_parse_annotation_id_invalid() {
        let invalid_ids = vec!["", "abc 123", "abc$123", "abc@123", "abc#123"];
        for id_str in invalid_ids {
            let parsed = AnnotationId::from_str(id_str);
            assert!(
                parsed.is_err(),
                "Invalid annotation ID '{}' should fail to parse",
                id_str
            );
        }
    }
}
