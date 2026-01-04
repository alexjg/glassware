use std::path::{Path, PathBuf};
use thiserror::Error;

use crate::annotation::Annotation;
use crate::config::Config;
use crate::parser::markdown::parse_markdown_file;
use crate::parser::rust::parse_rust_file;
use crate::parser::typescript::parse_typescript_file;
use ignore::WalkBuilder;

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

/// Scan all markdown files recursively from the project root for annotations.
/// Respects .gitignore rules.
pub fn scan_markdown_files(root: &Path, config: &Config) -> anyhow::Result<Vec<Annotation>> {
    let mut annotations = Vec::new();

    for result in WalkBuilder::new(root)
        .hidden(false) // Don't skip hidden files by default
        .git_ignore(true) // Respect .gitignore
        .build()
    {
        let entry = result?;
        let path = entry.path();

        // Only process .md files
        if let Some(ext) = path.extension() {
            if ext == "md" && entry.file_type().map_or(false, |ft| ft.is_file()) {
                let file_annotations = parse_markdown_file(path, config)?;
                annotations.extend(file_annotations);
            }
        }
    }

    Ok(annotations)
}

/// Scan all TypeScript files recursively from the project root for annotations.
/// Respects .gitignore rules (automatically excludes node_modules if gitignored).
pub fn scan_typescript_files(root: &Path, config: &Config) -> anyhow::Result<Vec<Annotation>> {
    let mut annotations = Vec::new();

    for result in WalkBuilder::new(root)
        .hidden(false) // Don't skip hidden files by default
        .git_ignore(true) // Respect .gitignore
        .build()
    {
        let entry = result?;
        let path = entry.path();

        // Only process .ts files (not .tsx for MVP)
        if let Some(ext) = path.extension() {
            if ext == "ts" && entry.file_type().map_or(false, |ft| ft.is_file()) {
                let file_annotations = parse_typescript_file(path, config)?;
                annotations.extend(file_annotations);
            }
        }
    }

    Ok(annotations)
}

/// Scan all Rust files recursively from the project root for annotations.
/// Respects .gitignore rules.
pub fn scan_rust_files(root: &Path, config: &Config) -> anyhow::Result<Vec<Annotation>> {
    let mut annotations = Vec::new();

    for result in WalkBuilder::new(root)
        .hidden(false) // Don't skip hidden files by default
        .git_ignore(true) // Respect .gitignore
        .build()
    {
        let entry = result?;
        let path = entry.path();

        if let Some(ext) = path.extension() {
            if ext == "rs" && entry.file_type().map_or(false, |ft| ft.is_file()) {
                let file_annotations = parse_rust_file(path, config)?;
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
}

/// Scan all project files (markdown, TypeScript, and Rust) for annotations.
pub fn scan_all_files(root: &Path, config: &Config) -> anyhow::Result<Vec<Annotation>> {
    let mut annotations = scan_markdown_files(root, config)?;
    annotations.extend(scan_typescript_files(root, config)?);
    annotations.extend(scan_rust_files(root, config)?);
    Ok(annotations)
}
