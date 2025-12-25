mod annotation_id;
pub use annotation_id::AnnotationId;
pub mod location;
mod node_type;
pub use node_type::NodeType;

use serde::{Serialize, Serializer};
use std::collections::HashMap;

pub use location::SourceLocation;

/// An annotation linking prose to code.
#[derive(Debug, Clone)]
pub struct Annotation {
    /// Unique identifier for this annotation (typically a UUID).
    pub id: AnnotationId,
    /// The type of annotation (e.g., "requirement", "implementation").
    pub node_type: NodeType,
    /// The source location where this annotation was found.
    pub location: SourceLocation,
    /// Additional attributes (each attribute can have multiple comma-separated values).
    pub attributes: HashMap<String, Vec<String>>,
    /// For implementations: IDs of requirements this implements.
    pub requirements: Vec<AnnotationId>,
}

impl Serialize for Annotation {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        use serde::ser::SerializeMap;

        let mut map = serializer.serialize_map(Some(4))?;

        map.serialize_entry("id", &self.id)?;
        map.serialize_entry("type", &self.node_type)?;
        map.serialize_entry("location", &self.location)?;

        // Merge requirements into attributes for serialization
        let mut combined_attributes = self.attributes.clone();
        if !self.requirements.is_empty() {
            combined_attributes.insert(
                "requirements".to_string(),
                self.requirements.iter().map(|a| a.to_string()).collect(),
            );
        }
        map.serialize_entry("attributes", &combined_attributes)?;

        map.end()
    }
}
