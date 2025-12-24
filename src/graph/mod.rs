use std::collections::{HashMap, HashSet};
use thiserror::Error;

use crate::annotation::Annotation;

#[derive(Error, Debug)]
pub enum GraphError {
    #[error(
        "Duplicate annotation ID: {id} (first at {first_location}, duplicate at {duplicate_location})"
    )]
    DuplicateId {
        id: String,
        first_location: String,
        duplicate_location: String,
    },

    #[error("Implementation {impl_id} references non-existent requirement: {req_id}")]
    MissingRequirement { impl_id: String, req_id: String },
}

/// A graph of annotations with nodes indexed by ID and edges from implementations to requirements.
#[derive(Debug)]
pub struct Graph {
    /// All annotations indexed by their ID.
    nodes: HashMap<String, Annotation>,
    /// Edges from implementation IDs to requirement IDs.
    #[expect(dead_code)]
    edges: HashMap<String, Vec<String>>,
    /// Set of requirement IDs that have at least one implementation.
    implemented_requirements: HashSet<String>,
}

impl Graph {
    /// Build a graph from a list of annotations.
    pub fn build(annotations: Vec<Annotation>) -> Result<Self, GraphError> {
        let mut nodes: HashMap<String, Annotation> = HashMap::new();
        let mut edges: HashMap<String, Vec<String>> = HashMap::new();
        let mut implemented_requirements: HashSet<String> = HashSet::new();

        // First pass: add all nodes and check for duplicates
        for annotation in annotations {
            if let Some(existing) = nodes.get(&annotation.id) {
                return Err(GraphError::DuplicateId {
                    id: annotation.id.clone(),
                    first_location: format!(
                        "{}:{}",
                        existing.location.file_path.display(),
                        existing.location.start_line
                    ),
                    duplicate_location: format!(
                        "{}:{}",
                        annotation.location.file_path.display(),
                        annotation.location.start_line
                    ),
                });
            }
            nodes.insert(annotation.id.clone(), annotation);
        }

        // Second pass: build edges and track implemented requirements
        for (id, annotation) in &nodes {
            if annotation.node_type == "implementation" && !annotation.requirements.is_empty() {
                edges.insert(id.clone(), annotation.requirements.clone());

                for req_id in &annotation.requirements {
                    implemented_requirements.insert(req_id.clone());
                }
            }
        }

        // Third pass: validate that all referenced requirements exist
        for (impl_id, req_ids) in &edges {
            for req_id in req_ids {
                if !nodes.contains_key(req_id) {
                    return Err(GraphError::MissingRequirement {
                        impl_id: impl_id.clone(),
                        req_id: req_id.clone(),
                    });
                }
            }
        }

        Ok(Self {
            nodes,
            edges,
            implemented_requirements,
        })
    }

    /// Get all requirements (annotations with type "requirement").
    pub fn requirements(&self) -> Vec<&Annotation> {
        self.nodes
            .values()
            .filter(|a| a.node_type == "requirement")
            .collect()
    }

    /// Get all implementations (annotations with type "implementation").
    pub fn implementations(&self) -> Vec<&Annotation> {
        self.nodes
            .values()
            .filter(|a| a.node_type == "implementation")
            .collect()
    }

    /// Get requirements that have no implementations.
    pub fn unimplemented_requirements(&self) -> Vec<&Annotation> {
        self.nodes
            .values()
            .filter(|a| {
                a.node_type == "requirement" && !self.implemented_requirements.contains(&a.id)
            })
            .collect()
    }

    /// Get requirements that have at least one implementation.
    #[expect(dead_code)]
    pub fn implemented_requirements(&self) -> Vec<&Annotation> {
        self.nodes
            .values()
            .filter(|a| {
                a.node_type == "requirement" && self.implemented_requirements.contains(&a.id)
            })
            .collect()
    }

    /// Get the total number of nodes in the graph.
    #[expect(dead_code)]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
}
