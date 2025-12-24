use std::path::PathBuf;

/// Represents a location in source code.
#[derive(Debug, Clone)]
pub struct SourceLocation {
    /// The path to the file.
    pub file_path: PathBuf,
    /// The starting line number (1-indexed).
    pub start_line: usize,
    /// The ending line number (1-indexed).
    pub end_line: usize,
}
