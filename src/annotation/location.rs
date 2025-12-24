use std::path::PathBuf;
use serde::Serialize;

/// Represents a location in source code.
#[derive(Debug, Clone, Serialize)]
pub struct SourceLocation {
    /// The path to the file.
    pub file_path: PathBuf,
    /// The starting line number (1-indexed).
    pub start_line: usize,
    /// The ending line number (1-indexed).
    pub end_line: usize,
    /// The starting column number (0-indexed), if available.
    pub start_column: Option<usize>,
    /// The ending column number (0-indexed), if available.
    pub end_column: Option<usize>,
}

impl SourceLocation {
    /// Format the location for display.
    /// Shows the file path and line range (or single line if start == end).
    pub fn display(&self) -> String {
        if self.start_line == self.end_line {
            format!("{}:{}", self.file_path.display(), self.start_line)
        } else {
            format!(
                "{}:{}-{}",
                self.file_path.display(),
                self.start_line,
                self.end_line
            )
        }
    }
}
