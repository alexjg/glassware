pub mod location;

use std::collections::HashMap;

pub use location::SourceLocation;

/// An annotation linking prose to code.
#[derive(Debug, Clone)]
pub struct Annotation {
    /// Unique identifier for this annotation (typically a UUID).
    pub id: String,
    /// The type of annotation (e.g., "requirement", "implementation").
    pub node_type: String,
    /// The source location where this annotation was found.
    pub location: SourceLocation,
    /// Additional attributes (key-value pairs).
    pub attributes: HashMap<String, String>,
    /// For implementations: IDs of requirements this implements.
    pub requirements: Vec<String>,
}
