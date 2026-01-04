use serde::Serialize;

use super::{NodeReference, SpannedValue};

/// An attribute value, which can be either plain strings or node references.
///
/// Which variant is used depends on the annotation's node type and the
/// `edge_types` configuration - attributes listed in `edge_types` are parsed
/// as `References`, all others as `Strings`.
#[derive(Debug, Clone, Serialize)]
pub enum AttributeValue {
    /// Plain string values (for attributes not defined in `edge_types`).
    Strings(Vec<SpannedValue<String>>),
    /// Node references (for attributes defined in `edge_types`).
    References(Vec<SpannedValue<NodeReference>>),
}

impl AttributeValue {
    /// Check if this attribute contains any wip references.
    pub fn has_wip_references(&self) -> bool {
        match self {
            AttributeValue::Strings(_) => false,
            AttributeValue::References(refs) => refs.iter().any(|r| r.value.is_wip()),
        }
    }

    /// Get the number of values in this attribute.
    pub fn len(&self) -> usize {
        match self {
            AttributeValue::Strings(v) => v.len(),
            AttributeValue::References(v) => v.len(),
        }
    }

    /// Check if this attribute has no values.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::SourceSpan;
    use crate::config::Config;

    #[test]
    fn test_has_wip_references_strings() {
        let attr = AttributeValue::Strings(vec![SpannedValue::new(
            "hello".to_string(),
            SourceSpan::new(0, 5),
        )]);
        assert!(!attr.has_wip_references());
    }

    #[test]
    fn test_has_wip_references_resolved() {
        let config = Config::default_config();
        let attr = AttributeValue::References(vec![SpannedValue::new(
            NodeReference::parse("requirement--a1b2c3d4", &config).unwrap(),
            SourceSpan::new(0, 14),
        )]);
        assert!(!attr.has_wip_references());
    }

    #[test]
    fn test_has_wip_references_wip() {
        let config = Config::default_config();
        let attr = AttributeValue::References(vec![SpannedValue::new(
            NodeReference::parse("requirement-login--wip", &config).unwrap(),
            SourceSpan::new(0, 22),
        )]);
        assert!(attr.has_wip_references());
    }

    #[test]
    fn test_len() {
        let attr = AttributeValue::Strings(vec![
            SpannedValue::new("a".to_string(), SourceSpan::new(0, 1)),
            SpannedValue::new("b".to_string(), SourceSpan::new(2, 3)),
        ]);
        assert_eq!(attr.len(), 2);
        assert!(!attr.is_empty());
    }
}
