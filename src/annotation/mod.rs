mod annotation_id;
pub use annotation_id::AnnotationId;
mod attribute_name;
pub use attribute_name::AttributeName;
mod edge_type_name;
pub use edge_type_name::EdgeTypeName;
pub mod location;
mod node_type;
pub use node_type::NodeType;

use serde::Serialize;
use std::collections::HashMap;

pub use location::SourceLocation;

/// An annotation linking prose to code.
#[derive(Debug, Clone, Serialize)]
pub struct Annotation {
    /// Unique identifier for this annotation (typically a UUID).
    pub id: AnnotationId,
    /// The type of annotation (e.g., "requirement", "implementation").
    #[serde(rename = "type")]
    pub node_type: NodeType,
    /// The source location where this annotation was found.
    pub location: SourceLocation,
    /// Additional attributes (each attribute can have multiple comma-separated values).
    pub attributes: HashMap<String, Vec<String>>,
}
