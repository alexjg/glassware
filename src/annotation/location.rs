use std::path::{Path, PathBuf};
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
    /// The starting column number (0-indexed).
    pub start_column: usize,
    /// The ending column number (0-indexed).
    pub end_column: usize,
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

    /// Read the annotated text from the source file, relative to a root directory.
    ///
    /// If the file_path is relative, it will be resolved relative to `root`.
    /// Returns None if the file cannot be read or the lines are out of bounds.
    pub fn read_text_from_root(&self, root: &Path) -> Option<String> {
        let path = if self.file_path.is_absolute() {
            self.file_path.clone()
        } else {
            root.join(&self.file_path)
        };

        let content = std::fs::read_to_string(&path).ok()?;
        let lines: Vec<&str> = content.lines().collect();

        // Bounds check (lines are 1-indexed)
        if self.start_line == 0 || self.end_line == 0 {
            return None;
        }
        if self.start_line > lines.len() || self.end_line > lines.len() {
            return None;
        }

        // Extract lines (converting from 1-indexed to 0-indexed)
        let start_idx = self.start_line - 1;
        let end_idx = self.end_line; // exclusive, so no -1 needed

        let extracted: Vec<&str> = lines[start_idx..end_idx].to_vec();

        if extracted.is_empty() {
            return None;
        }

        // Join lines and trim whitespace
        let text = extracted.join("\n");
        Some(text.trim().to_string())
    }
}
