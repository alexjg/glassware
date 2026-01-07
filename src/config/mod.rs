use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use thiserror::Error;

use crate::annotation::{AttributeName, EdgeTypeName, NodeType};
use crate::filter::{parse_filter, FilterExpr, ParseError};

// ============================================================================
// Raw Configuration Types (for TOML deserialization)
// ============================================================================

/// Raw configuration as parsed from TOML, before validation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RawConfig {
    node_types: Vec<String>,
    edge_types: HashMap<String, RawEdgeType>,
    #[serde(default)]
    queries: HashMap<String, RawQuery>,
}

/// Raw edge type definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RawEdgeType {
    attribute: String,
    from: String,
    to: String,
}

/// Raw query definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RawQuery {
    filter: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    group_by: Option<String>,
}

// ============================================================================
// Validated Configuration Types
// ============================================================================

/// Configuration for glassware projects.
///
/// This type is guaranteed to be valid - it can only be constructed via
/// `from_raw()` which performs validation, or via `default_config()`.
#[derive(Debug, Clone)]
pub struct Config {
    /// Valid node types (e.g., "requirement", "implementation")
    pub node_types: Vec<NodeType>,

    /// Edge type definitions, keyed by edge type name
    pub edge_types: HashMap<EdgeTypeName, EdgeType>,

    /// Named queries for filtering and grouping nodes
    pub queries: HashMap<String, Query>,
}

/// Defines an edge type between two node types.
#[derive(Debug, Clone)]
pub struct EdgeType {
    /// The attribute name on the "from" node that contains target IDs
    pub attribute: AttributeName,

    /// The node type that this edge originates from
    pub from: NodeType,

    /// The node type that this edge points to
    pub to: NodeType,
}

/// A named query for filtering and grouping nodes.
#[derive(Debug, Clone)]
pub struct Query {
    /// Original filter string (for serialization)
    pub filter_str: String,

    /// Parsed filter expression
    pub filter: FilterExpr,

    /// Optional path expression for grouping results
    pub group_by: Option<String>,
}

// ============================================================================
// Config Implementation
// ============================================================================

impl Config {
    /// Returns the default configuration for glassware projects.
    ///
    /// Includes requirement/implementation types, implements edge,
    /// and basic queries (unmet-requirements, impls).
    // glassware[type="implementation", id="default-config--9fa1de71", requirements="requirement-default-config--82288146"]
    pub fn default_config() -> Self {
        let mut edge_types = HashMap::new();
        edge_types.insert(
            EdgeTypeName::from_str("implements").unwrap(),
            EdgeType {
                attribute: AttributeName::from_str("requirements").unwrap(),
                from: NodeType::from_str("implementation").unwrap(),
                to: NodeType::from_str("requirement").unwrap(),
            },
        );

        let mut queries = HashMap::new();
        let unmet_filter_str = "type:requirement AND NOT exists(incoming.implements)".to_string();
        queries.insert(
            "unmet-requirements".to_string(),
            Query {
                filter_str: unmet_filter_str.clone(),
                filter: parse_filter(&unmet_filter_str).expect("default query should be valid"),
                group_by: None,
            },
        );
        let impls_filter_str = "type:implementation".to_string();
        queries.insert(
            "impls".to_string(),
            Query {
                filter_str: impls_filter_str.clone(),
                filter: parse_filter(&impls_filter_str).expect("default query should be valid"),
                group_by: None,
            },
        );

        Config {
            node_types: vec![
                NodeType::from_str("requirement").unwrap(),
                NodeType::from_str("implementation").unwrap(),
            ],
            edge_types,
            queries,
        }
    }

    /// Parse and validate a raw configuration.
    ///
    /// This is the only way to construct a Config from external data,
    /// ensuring all Config instances are valid.
    pub fn from_raw(raw: RawConfig) -> Result<Self, ConfigError> {
        // Validate and parse node types
        if raw.node_types.is_empty() {
            return Err(ConfigError::ValidationError(
                "node_types cannot be empty".to_string(),
            ));
        }

        let node_types: Vec<NodeType> = raw
            .node_types
            .iter()
            .map(|s| {
                NodeType::from_str(s).map_err(|_| {
                    ConfigError::ValidationError(format!(
                        "Invalid node type '{}': cannot be empty or whitespace",
                        s
                    ))
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        // Validate and parse edge types
        let mut edge_types = HashMap::new();
        for (edge_name, raw_edge) in raw.edge_types {
            // Parse and validate edge name
            let edge_type_name = EdgeTypeName::from_str(&edge_name).map_err(|e| {
                ConfigError::ValidationError(format!("Invalid edge type name: {}", e))
            })?;

            // Parse and validate attribute name
            let attribute_name = AttributeName::from_str(&raw_edge.attribute).map_err(|e| {
                ConfigError::ValidationError(format!(
                    "Invalid attribute name in edge type '{}': {}",
                    edge_name, e
                ))
            })?;

            // Parse and validate 'from' type
            let from_type = NodeType::from_str(&raw_edge.from).map_err(|_| {
                ConfigError::ValidationError(format!(
                    "Invalid 'from' type '{}' in edge type '{}'",
                    raw_edge.from, edge_name
                ))
            })?;

            if !node_types.contains(&from_type) {
                return Err(ConfigError::ValidationError(format!(
                    "Edge type '{}' references unknown 'from' node type '{}'. Available types: {}",
                    edge_name,
                    raw_edge.from,
                    node_types
                        .iter()
                        .map(|t| t.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )));
            }

            // Parse and validate 'to' type
            let to_type = NodeType::from_str(&raw_edge.to).map_err(|_| {
                ConfigError::ValidationError(format!(
                    "Invalid 'to' type '{}' in edge type '{}'",
                    raw_edge.to, edge_name
                ))
            })?;

            if !node_types.contains(&to_type) {
                return Err(ConfigError::ValidationError(format!(
                    "Edge type '{}' references unknown 'to' node type '{}'. Available types: {}",
                    edge_name,
                    raw_edge.to,
                    node_types
                        .iter()
                        .map(|t| t.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )));
            }

            edge_types.insert(
                edge_type_name,
                EdgeType {
                    attribute: attribute_name,
                    from: from_type,
                    to: to_type,
                },
            );
        }

        // Parse and validate queries
        let mut queries = HashMap::new();
        for (name, raw_query) in raw.queries {
            // Parse the filter expression
            let filter = parse_filter(&raw_query.filter).map_err(|e| {
                ConfigError::ValidationError(format!(
                    "Invalid filter in query '{}': {}",
                    name, e
                ))
            })?;

            queries.insert(
                name,
                Query {
                    filter_str: raw_query.filter,
                    filter,
                    group_by: raw_query.group_by,
                },
            );
        }

        Ok(Config {
            node_types,
            edge_types,
            queries,
        })
    }

    /// Load configuration from glassware.toml, searching upward from current directory.
    ///
    /// Walks up the directory tree looking for glassware.toml, stopping at filesystem root.
    pub fn load() -> Result<(Self, PathBuf), ConfigError> {
        let mut current = std::env::current_dir()?;

        loop {
            let config_path = current.join("glassware.toml");
            if config_path.exists() {
                let content = fs::read_to_string(&config_path)
                    .map_err(|e| ConfigError::ReadError(config_path.clone(), e))?;

                let raw_config: RawConfig = toml::from_str(&content)
                    .map_err(|e| ConfigError::ParseError(config_path.clone(), e))?;

                let config = Config::from_raw(raw_config)?;
                return Ok((config, current));
            }

            match current.parent() {
                Some(parent) => current = parent.to_path_buf(),
                None => return Err(ConfigError::NotFound),
            }
        }
    }

    /// Write this configuration to a glassware.toml file.
    pub fn write_to_file(&self, path: &Path) -> Result<(), ConfigError> {
        // Convert back to raw format for serialization
        let raw = RawConfig {
            node_types: self.node_types.iter().map(|t| t.to_string()).collect(),
            edge_types: self
                .edge_types
                .iter()
                .map(|(name, edge)| {
                    (
                        name.to_string(),
                        RawEdgeType {
                            attribute: edge.attribute.to_string(),
                            from: edge.from.to_string(),
                            to: edge.to.to_string(),
                        },
                    )
                })
                .collect(),
            queries: self
                .queries
                .iter()
                .map(|(name, query)| {
                    (
                        name.clone(),
                        RawQuery {
                            filter: query.filter_str.clone(),
                            group_by: query.group_by.clone(),
                        },
                    )
                })
                .collect(),
        };

        let content = toml::to_string_pretty(&raw).map_err(|e| ConfigError::SerializeError(e))?;

        fs::write(path, content).map_err(|e| ConfigError::WriteError(path.to_path_buf(), e))?;

        Ok(())
    }
}

// ============================================================================
// Errors
// ============================================================================

#[derive(Error, Debug)]
pub enum ConfigError {
    #[error("Could not find glassware.toml. Run 'glassware init' to create a configuration file.")]
    NotFound,

    #[error("Failed to read config file {0}: {1}")]
    ReadError(PathBuf, #[source] std::io::Error),

    #[error("Failed to parse config file {0}: {1}")]
    ParseError(PathBuf, #[source] toml::de::Error),

    #[error("Configuration validation failed: {0}")]
    ValidationError(String),

    #[error("Failed to serialize config: {0}")]
    SerializeError(#[source] toml::ser::Error),

    #[error("Failed to write config file {0}: {1}")]
    WriteError(PathBuf, #[source] std::io::Error),

    #[error("Failed to get current directory: {0}")]
    CurrentDirError(#[from] std::io::Error),
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config_is_valid() {
        let config = Config::default_config();
        assert_eq!(config.node_types.len(), 2);
        assert_eq!(config.edge_types.len(), 1);
    }

    #[test]
    fn test_deserialize_simple_config() {
        let toml_str = r#"
            node_types = ["requirement", "implementation"]

            [edge_types.implements]
            attribute = "requirements"
            from = "implementation"
            to = "requirement"
        "#;

        let raw: RawConfig = toml::from_str(toml_str).unwrap();
        let config = Config::from_raw(raw).unwrap();
        assert_eq!(config.node_types.len(), 2);
        assert_eq!(config.edge_types.len(), 1);
    }

    #[test]
    fn test_deserialize_with_queries() {
        let toml_str = r#"
            node_types = ["requirement", "implementation"]

            [edge_types.implements]
            attribute = "requirements"
            from = "implementation"
            to = "requirement"

            [queries.unmet-requirements]
            filter = "type:requirement AND NOT exists(incoming.implements)"

            [queries.impls]
            filter = "type:implementation"
            group_by = "outgoing.implements"
        "#;

        let raw: RawConfig = toml::from_str(toml_str).unwrap();
        let config = Config::from_raw(raw).unwrap();
        assert_eq!(config.queries.len(), 2);
        assert!(config.queries.contains_key("unmet-requirements"));
        assert!(config.queries.contains_key("impls"));
        assert!(config.queries["impls"].group_by.is_some());
    }

    #[test]
    fn test_validation_rejects_empty_node_types() {
        let raw = RawConfig {
            node_types: vec![],
            edge_types: HashMap::new(),
            queries: HashMap::new(),
        };
        assert!(Config::from_raw(raw).is_err());
    }

    #[test]
    fn test_validation_rejects_invalid_from_type() {
        let mut edge_types = HashMap::new();
        edge_types.insert(
            "implements".to_string(),
            RawEdgeType {
                attribute: "requirements".to_string(),
                from: "nonexistent".to_string(),
                to: "requirement".to_string(),
            },
        );

        let raw = RawConfig {
            node_types: vec!["requirement".to_string()],
            edge_types,
            queries: HashMap::new(),
        };
        let err = Config::from_raw(raw).unwrap_err();
        assert!(matches!(err, ConfigError::ValidationError(_)));
    }

    #[test]
    fn test_validation_rejects_invalid_to_type() {
        let mut edge_types = HashMap::new();
        edge_types.insert(
            "implements".to_string(),
            RawEdgeType {
                attribute: "requirements".to_string(),
                from: "implementation".to_string(),
                to: "nonexistent".to_string(),
            },
        );

        let raw = RawConfig {
            node_types: vec!["implementation".to_string()],
            edge_types,
            queries: HashMap::new(),
        };
        let err = Config::from_raw(raw).unwrap_err();
        assert!(matches!(err, ConfigError::ValidationError(_)));
    }

    #[test]
    fn test_invalid_edge_name() {
        let mut edge_types = HashMap::new();
        edge_types.insert(
            "invalid-name".to_string(),
            RawEdgeType {
                attribute: "attr".to_string(),
                from: "requirement".to_string(),
                to: "implementation".to_string(),
            },
        );

        let raw = RawConfig {
            node_types: vec!["requirement".to_string(), "implementation".to_string()],
            edge_types,
            queries: HashMap::new(),
        };
        let err = Config::from_raw(raw).unwrap_err();
        assert!(matches!(err, ConfigError::ValidationError(_)));
    }

    #[test]
    fn test_invalid_attribute_name() {
        let mut edge_types = HashMap::new();
        edge_types.insert(
            "implements".to_string(),
            RawEdgeType {
                attribute: "invalid-attr".to_string(),
                from: "requirement".to_string(),
                to: "implementation".to_string(),
            },
        );

        let raw = RawConfig {
            node_types: vec!["requirement".to_string(), "implementation".to_string()],
            edge_types,
            queries: HashMap::new(),
        };
        let err = Config::from_raw(raw).unwrap_err();
        assert!(matches!(err, ConfigError::ValidationError(_)));
    }

    #[test]
    fn test_default_config_queries_parse_successfully() {
        let config = Config::default_config();

        // Verify that default queries have valid parsed filters
        assert!(config.queries.contains_key("unmet-requirements"));
        assert!(config.queries.contains_key("impls"));

        // Verify filter strings are preserved
        assert_eq!(
            config.queries["unmet-requirements"].filter_str,
            "type:requirement AND NOT exists(incoming.implements)"
        );
        assert_eq!(
            config.queries["impls"].filter_str,
            "type:implementation"
        );
    }

    #[test]
    fn test_invalid_filter_syntax_rejected() {
        let toml_str = r#"
            node_types = ["requirement", "implementation"]

            [edge_types.implements]
            attribute = "requirements"
            from = "implementation"
            to = "requirement"

            [queries.bad_query]
            filter = "invalid syntax here!!!"
        "#;

        let raw: RawConfig = toml::from_str(toml_str).unwrap();
        let err = Config::from_raw(raw).unwrap_err();
        assert!(matches!(err, ConfigError::ValidationError(_)));

        // Verify error message mentions the query name and filter issue
        let err_msg = err.to_string();
        assert!(err_msg.contains("bad_query"));
        assert!(err_msg.contains("Invalid filter"));
    }

    #[test]
    fn test_valid_filter_accepted() {
        let toml_str = r#"
            node_types = ["requirement", "implementation"]

            [edge_types.implements]
            attribute = "requirements"
            from = "implementation"
            to = "requirement"

            [queries.my_query]
            filter = "type:requirement AND exists(incoming.implements)"
        "#;

        let raw: RawConfig = toml::from_str(toml_str).unwrap();
        let config = Config::from_raw(raw).unwrap();

        assert!(config.queries.contains_key("my_query"));
        assert_eq!(
            config.queries["my_query"].filter_str,
            "type:requirement AND exists(incoming.implements)"
        );
    }

    #[test]
    fn test_config_round_trip_preserves_filters() {
        use tempfile::TempDir;

        let temp_dir = TempDir::new().unwrap();
        let config_path = temp_dir.path().join("glassware.toml");

        // Create a config with a query
        let config = Config::default_config();

        // Write it to file
        config.write_to_file(&config_path).unwrap();

        // Read it back
        let content = std::fs::read_to_string(&config_path).unwrap();
        let raw: RawConfig = toml::from_str(&content).unwrap();
        let loaded_config = Config::from_raw(raw).unwrap();

        // Verify queries are preserved
        assert_eq!(
            loaded_config.queries["unmet-requirements"].filter_str,
            config.queries["unmet-requirements"].filter_str
        );
        assert_eq!(
            loaded_config.queries["impls"].filter_str,
            config.queries["impls"].filter_str
        );
    }
}
