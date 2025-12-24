pub mod location;

use std::collections::HashMap;
use serde::Serialize;

pub use location::SourceLocation;

/// An annotation linking prose to code.
#[derive(Debug, Clone, Serialize)]
pub struct Annotation {
    /// Unique identifier for this annotation (typically a UUID).
    pub id: String,
    /// The type of annotation (e.g., "requirement", "implementation").
    pub node_type: String,
    /// The source location where this annotation was found.
    pub location: SourceLocation,
    /// Additional attributes (each attribute can have multiple comma-separated values).
    pub attributes: HashMap<String, Vec<String>>,
    /// For implementations: IDs of requirements this implements.
    pub requirements: Vec<String>,
}
