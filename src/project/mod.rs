use std::path::{Path, PathBuf};
use thiserror::Error;

use crate::annotation::Annotation;
use crate::parser::markdown::parse_markdown_file;
use crate::parser::typescript::parse_typescript_file;

/// Find the project root by searching for a .git directory.
///
/// Starts from the current directory and walks up the directory tree
/// until a .git directory is found.
pub fn find_project_root() -> Result<PathBuf, ProjectError> {
    let mut current = std::env::current_dir()?;

    loop {
        if current.join(".git").exists() {
            return Ok(current);
        }

        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => return Err(ProjectError::GitDirNotFound),
        }
    }
}

/// Scan all markdown files in the design/ directory for annotations.
pub fn scan_markdown_files(root: &Path) -> anyhow::Result<Vec<Annotation>> {
    // Build the glob pattern as a string (not using path join for the wildcard)
    let design_dir = root.join("design");
    let pattern_str = format!("{}/*.md", design_dir.display());

    let mut annotations = Vec::new();

    for entry in glob::glob(&pattern_str)? {
        let path = entry?;
        let file_annotations = parse_markdown_file(&path)?;
        annotations.extend(file_annotations);
    }

    Ok(annotations)
}

/// Scan all TypeScript files for annotations.
/// Looks in src/, packages/, and apps/ directories.
pub fn scan_typescript_files(root: &Path) -> anyhow::Result<Vec<Annotation>> {
    let mut annotations = Vec::new();

    // Common source directories
    let source_dirs = ["src", "packages", "apps"];

    for dir in &source_dirs {
        let dir_path = root.join(dir);
        if !dir_path.exists() {
            continue;
        }

        // Scan both .ts and .tsx files
        for ext in &["ts", "tsx"] {
            let pattern = dir_path.join("**").join(format!("*.{}", ext));
            let pattern_str = pattern.to_string_lossy();

            for entry in glob::glob(&pattern_str)? {
                let path = entry?;
                // Skip node_modules
                if path.to_string_lossy().contains("node_modules") {
                    continue;
                }
                let file_annotations = parse_typescript_file(&path)?;
                annotations.extend(file_annotations);
            }
        }
    }

    Ok(annotations)
}

#[derive(Error, Debug)]
pub enum ProjectError {
    #[error("Could not find .git directory. Are you inside a git repository?")]
    GitDirNotFound,

    #[error("Failed to get current directory: {0}")]
    CurrentDirError(#[from] std::io::Error),

    #[error("Failed to scan files: {0}")]
    GlobError(#[from] glob::GlobError),

    #[error("Invalid glob pattern: {0}")]
    PatternError(#[from] glob::PatternError),
}

/// Scan all project files (markdown and TypeScript) for annotations.
pub fn scan_all_files(root: &Path) -> anyhow::Result<Vec<Annotation>> {
    let mut annotations = scan_markdown_files(root)?;
    annotations.extend(scan_typescript_files(root)?);
    Ok(annotations)
}
