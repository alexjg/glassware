mod annotation_id;
pub use annotation_id::{generate_short_id, AnnotationId};
mod attribute_name;
pub use attribute_name::AttributeName;
mod edge_type_name;
pub use edge_type_name::EdgeTypeName;
pub mod location;
mod node_type;
pub use node_type::NodeType;
mod span;
pub use span::{serialize_spanned_value, SourceSpan, SpannedValue};
mod node_reference;
pub use node_reference::{NodeReference, ParseNodeReferenceError};
mod id_attribute;
pub use id_attribute::{IdAttribute, ParseIdAttributeError};
mod attribute_value;
pub use attribute_value::AttributeValue;

use serde::{Serialize, Serializer};
use std::collections::HashMap;

pub use location::SourceLocation;

/// An annotation linking prose to code.
#[derive(Debug, Clone, Serialize)]
pub struct Annotation {
    /// The id attribute with source spans.
    /// For single-line annotations, this contains one element.
    /// For begin/end pairs, this contains two elements (begin span, then end span).
    /// All elements have the same IdAttribute value; only the spans differ.
    #[serde(rename = "id", serialize_with = "serialize_id_spans")]
    pub id_spans: Vec<SpannedValue<IdAttribute>>,
    /// The type of annotation (e.g., "requirement", "implementation").
    #[serde(rename = "type")]
    pub node_type: NodeType,
    /// The source location where this annotation was found (for display purposes).
    pub location: SourceLocation,
    /// Additional attributes, either as plain strings or node references.
    #[serde(serialize_with = "serialize_attributes")]
    pub attributes: HashMap<AttributeName, AttributeValue>,
}

/// Serialize id_spans as just the id string for backward compatibility.
fn serialize_id_spans<S>(
    id_spans: &[SpannedValue<IdAttribute>],
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    // Serialize as the source string representation from the first span
    // (all spans have the same value, just different source locations)
    id_spans
        .first()
        .map(|s| s.value.to_source_string())
        .unwrap_or_default()
        .serialize(serializer)
}

/// Serialize attributes as HashMap<String, Vec<String>> for backward compatibility.
fn serialize_attributes<S>(
    attributes: &HashMap<AttributeName, AttributeValue>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    use serde::ser::SerializeMap;
    let mut map = serializer.serialize_map(Some(attributes.len()))?;
    for (key, value) in attributes {
        let values: Vec<String> = match value {
            AttributeValue::Strings(v) => v.iter().map(|s| s.value.clone()).collect(),
            AttributeValue::References(v) => v.iter().map(|r| r.value.to_source_string()).collect(),
        };
        map.serialize_entry(&key.to_string(), &values)?;
    }
    map.end()
}

impl Annotation {
    /// Create an annotation from parsed data, converting string attributes to proper References
    /// using the config's edge type mappings.
    ///
    /// `id_spans` contains one or more spans for the ID attribute:
    /// - Single-line annotations have one span
    /// - Begin/end pairs have two spans (begin, then end)
    ///
    /// Returns an error if an edge attribute value cannot be parsed as a valid reference.
    pub fn from_parsed(
        id_spans: Vec<SpannedValue<IdAttribute>>,
        node_type: NodeType,
        location: SourceLocation,
        attributes: HashMap<String, Vec<SpannedValue<String>>>,
        config: &crate::config::Config,
    ) -> Result<Self, crate::parser::ParserError> {
        debug_assert!(!id_spans.is_empty(), "id_spans must not be empty");
        debug_assert!(
            id_spans.windows(2).all(|w| w[0].value == w[1].value),
            "all id_spans must have the same IdAttribute value"
        );

        // Build a mapping from attribute name to target node type
        let attr_to_target: HashMap<&AttributeName, &NodeType> = config
            .edge_types
            .values()
            .map(|et| (&et.attribute, &et.to))
            .collect();

        // Convert attributes: edge attributes become References, others stay as Strings
        let mut new_attributes = HashMap::new();
        for (key, values) in attributes {
            let attr_name = AttributeName::from_str(&key)
                .unwrap_or_else(|_| AttributeName::from_str("unknown").unwrap());

            let attr_value = if let Some(target_type) = attr_to_target.get(&attr_name) {
                // This is an edge attribute - convert to References
                let mut refs = Vec::new();
                for spanned_value in values {
                    let node_ref = NodeReference::from_attribute_value(
                        &spanned_value.value,
                        target_type,
                        config,
                    )
                    .map_err(|e| {
                        crate::parser::ParserError::InvalidReference {
                            value: spanned_value.value.clone(),
                            attribute: key.clone(),
                            file: location.file_path.display().to_string(),
                            line: location.start_line,
                            details: e.to_string(),
                        }
                    })?;
                    refs.push(SpannedValue::new(node_ref, spanned_value.span));
                }
                AttributeValue::References(refs)
            } else {
                // Not an edge attribute - keep as Strings
                AttributeValue::Strings(values)
            };

            new_attributes.insert(attr_name, attr_value);
        }

        Ok(Self {
            id_spans,
            node_type,
            location,
            attributes: new_attributes,
        })
    }

    /// Get the IdAttribute value for this annotation.
    /// All spans have the same value; this returns a reference to it.
    pub fn id(&self) -> &IdAttribute {
        &self
            .id_spans
            .first()
            .expect("id_spans must not be empty")
            .value
    }

    /// Get the NodeReference for this annotation (for graph indexing/matching).
    pub fn node_reference(&self) -> NodeReference {
        self.id().to_node_reference(&self.node_type)
    }

    /// Get the annotation ID if this annotation is resolved.
    /// Returns None if this is a WIP annotation.
    pub fn annotation_id(&self) -> Option<&AnnotationId> {
        self.id().id()
    }

    /// Check if this is a WIP annotation that needs to be wired up.
    pub fn is_wip(&self) -> bool {
        self.id().is_wip()
    }

    /// Convert attributes to legacy format (for serialization/compatibility).
    pub fn attributes_as_strings(&self) -> HashMap<String, Vec<String>> {
        self.attributes
            .iter()
            .map(|(key, value)| {
                let values = match value {
                    AttributeValue::Strings(v) => v.iter().map(|s| s.value.clone()).collect(),
                    AttributeValue::References(v) => {
                        v.iter().map(|r| r.value.to_source_string()).collect()
                    }
                };
                (key.to_string(), values)
            })
            .collect()
    }
}

use std::str::FromStr;

impl std::fmt::Display for Annotation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.id())
    }
}
