use std::path::PathBuf;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ParseError {
    #[error("Invalid hunk header format: {0}")]
    InvalidHunkHeader(String),

    #[error("Invalid file header format: {0}")]
    InvalidFileHeader(String),

    #[error("Unexpected line in diff: {0}")]
    UnexpectedLine(String),
}

/// Represents a diff for a single file.
#[derive(Debug, Clone, PartialEq)]
pub struct FileDiff {
    /// Path to the file in the old version (from --- header)
    pub old_path: PathBuf,
    /// Path to the file in the new version (from +++ header)
    pub new_path: PathBuf,
    /// All hunks for this file
    pub hunks: Vec<DiffHunk>,
}

/// Represents a single hunk in a diff.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffHunk {
    /// Starting line number in the old version (1-indexed)
    pub old_start: usize,
    /// Number of lines in the old version
    pub old_count: usize,
    /// Starting line number in the new version (1-indexed)
    pub new_start: usize,
    /// Number of lines in the new version
    pub new_count: usize,
    /// The hunk header line (includes context like function name)
    pub header: String,
    /// The actual diff lines (with ` `, `+`, `-` prefixes)
    pub lines: Vec<String>,
}

impl DiffHunk {
    /// Get the range of lines in the new file that were actually changed (added or modified).
    /// Returns (start_line, end_line) or None if there are no changes.
    pub fn changed_line_range(&self) -> Option<(usize, usize)> {
        let mut current_line = self.new_start;
        let mut min_changed: Option<usize> = None;
        let mut max_changed: Option<usize> = None;

        for line in &self.lines {
            if line.starts_with('+') {
                // This line was added
                min_changed = Some(min_changed.unwrap_or(current_line).min(current_line));
                max_changed = Some(max_changed.unwrap_or(current_line).max(current_line));
                current_line += 1;
            } else if line.starts_with(' ') {
                // Context line (unchanged)
                current_line += 1;
            } else if line.starts_with('-') {
                // Line was removed (doesn't increment current_line since it's not in the new file)
            }
        }

        if let (Some(min), Some(max)) = (min_changed, max_changed) {
            Some((min, max))
        } else {
            None
        }
    }
}

/// Parse unified diff output into structured file diffs.
///
/// Parses the output of `git diff` into a list of file diffs with hunks.
pub fn parse_unified_diff(diff_output: &str) -> Result<Vec<FileDiff>, ParseError> {
    let mut file_diffs = Vec::new();
    let mut current_file: Option<(PathBuf, PathBuf)> = None;
    let mut current_hunks = Vec::new();
    let mut current_hunk: Option<DiffHunk> = None;

    for line in diff_output.lines() {
        if line.starts_with("diff --git") {
            // Save current hunk if any before saving the file
            if let Some(hunk) = current_hunk.take() {
                current_hunks.push(hunk);
            }

            // Save previous file if any
            if let Some((old_path, new_path)) = current_file.take() {
                file_diffs.push(FileDiff {
                    old_path,
                    new_path,
                    hunks: std::mem::take(&mut current_hunks),
                });
            }
            // Reset for new file
            current_file = None;
        } else if line.starts_with("--- ") {
            // Old file path
            let path = parse_file_path(line, "---")?;
            if let Some((_, new_path)) = current_file.take() {
                current_file = Some((path, new_path));
            } else {
                current_file = Some((path, PathBuf::new()));
            }
        } else if line.starts_with("+++ ") {
            // New file path
            let path = parse_file_path(line, "+++")?;
            if let Some((old_path, _)) = current_file.take() {
                current_file = Some((old_path, path));
            } else {
                current_file = Some((PathBuf::new(), path));
            }
        } else if line.starts_with("@@") {
            // Save previous hunk if any
            if let Some(hunk) = current_hunk.take() {
                current_hunks.push(hunk);
            }
            // Parse hunk header
            current_hunk = Some(parse_hunk_header(line)?);
        } else if line.starts_with(' ') || line.starts_with('+') || line.starts_with('-') {
            // Hunk content line
            if let Some(ref mut hunk) = current_hunk {
                hunk.lines.push(line.to_string());
            }
        }
        // Skip other lines (like index, mode, etc.)
    }

    // Save last hunk if any
    if let Some(hunk) = current_hunk {
        current_hunks.push(hunk);
    }

    // Save last file if any
    if let Some((old_path, new_path)) = current_file {
        file_diffs.push(FileDiff {
            old_path,
            new_path,
            hunks: current_hunks,
        });
    }

    Ok(file_diffs)
}

/// Parse a file path from a --- or +++ line.
fn parse_file_path(line: &str, prefix: &str) -> Result<PathBuf, ParseError> {
    let rest = line.strip_prefix(prefix)
        .ok_or_else(|| ParseError::InvalidFileHeader(line.to_string()))?
        .trim();

    // Handle special cases like /dev/null for new/deleted files
    if rest == "/dev/null" {
        return Ok(PathBuf::from("/dev/null"));
    }

    // Remove the a/ or b/ prefix if present
    let path = if let Some(stripped) = rest.strip_prefix("a/") {
        stripped
    } else if let Some(stripped) = rest.strip_prefix("b/") {
        stripped
    } else {
        rest
    };

    Ok(PathBuf::from(path))
}

/// Parse a hunk header line like "@@ -10,5 +10,7 @@ function name"
fn parse_hunk_header(line: &str) -> Result<DiffHunk, ParseError> {
    // Extract the part between @@ markers
    let parts: Vec<&str> = line.split("@@").collect();
    if parts.len() < 2 {
        return Err(ParseError::InvalidHunkHeader(line.to_string()));
    }

    let range_part = parts[1].trim();
    let header = if parts.len() > 2 {
        parts[2..].join("@@").trim().to_string()
    } else {
        String::new()
    };

    // Parse the ranges like "-10,5 +10,7"
    let ranges: Vec<&str> = range_part.split_whitespace().collect();
    if ranges.len() != 2 {
        return Err(ParseError::InvalidHunkHeader(line.to_string()));
    }

    let old_range = parse_range(ranges[0], '-')?;
    let new_range = parse_range(ranges[1], '+')?;

    Ok(DiffHunk {
        old_start: old_range.0,
        old_count: old_range.1,
        new_start: new_range.0,
        new_count: new_range.1,
        header: line.to_string(),
        lines: Vec::new(),
    })
}

/// Parse a range like "-10,5" or "+10,7" into (start, count).
fn parse_range(range_str: &str, prefix: char) -> Result<(usize, usize), ParseError> {
    let range = range_str.strip_prefix(prefix)
        .ok_or_else(|| ParseError::InvalidHunkHeader(range_str.to_string()))?;

    if let Some((start_str, count_str)) = range.split_once(',') {
        let start = start_str.parse::<usize>()
            .map_err(|_| ParseError::InvalidHunkHeader(range_str.to_string()))?;
        let count = count_str.parse::<usize>()
            .map_err(|_| ParseError::InvalidHunkHeader(range_str.to_string()))?;
        Ok((start, count))
    } else {
        // Single line change: "-10" means start=10, count=1
        let start = range.parse::<usize>()
            .map_err(|_| ParseError::InvalidHunkHeader(range_str.to_string()))?;
        Ok((start, 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple_diff() {
        let diff = r#"diff --git a/src/test.rs b/src/test.rs
--- a/src/test.rs
+++ b/src/test.rs
@@ -1,3 +1,4 @@
 fn main() {
-    println!("hello");
+    println!("Hello, world!");
+    println!("Goodbye!");
 }
"#;

        let result = parse_unified_diff(diff).unwrap();
        assert_eq!(result.len(), 1);

        let file = &result[0];
        assert_eq!(file.old_path, PathBuf::from("src/test.rs"));
        assert_eq!(file.new_path, PathBuf::from("src/test.rs"));
        assert_eq!(file.hunks.len(), 1);

        let hunk = &file.hunks[0];
        assert_eq!(hunk.old_start, 1);
        assert_eq!(hunk.old_count, 3);
        assert_eq!(hunk.new_start, 1);
        assert_eq!(hunk.new_count, 4);
        assert_eq!(hunk.lines.len(), 5); // fn main, -, +, +, }
    }

    #[test]
    fn test_parse_multiple_hunks() {
        let diff = r#"diff --git a/src/lib.rs b/src/lib.rs
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,2 +1,3 @@
 fn foo() {
+    println!("foo");
 }
@@ -10,2 +11,2 @@
 fn bar() {
-    println!("old");
+    println!("new");
 }
"#;

        let result = parse_unified_diff(diff).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].hunks.len(), 2);

        let hunk1 = &result[0].hunks[0];
        assert_eq!(hunk1.old_start, 1);
        assert_eq!(hunk1.new_start, 1);

        let hunk2 = &result[0].hunks[1];
        assert_eq!(hunk2.old_start, 10);
        assert_eq!(hunk2.new_start, 11);
    }

    #[test]
    fn test_parse_multiple_files() {
        let diff = r#"diff --git a/src/a.rs b/src/a.rs
--- a/src/a.rs
+++ b/src/a.rs
@@ -1,1 +1,2 @@
 line1
+line2
diff --git a/src/b.rs b/src/b.rs
--- a/src/b.rs
+++ b/src/b.rs
@@ -1,2 +1,1 @@
 line1
-line2
"#;

        let result = parse_unified_diff(diff).unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].old_path, PathBuf::from("src/a.rs"));
        assert_eq!(result[1].old_path, PathBuf::from("src/b.rs"));
    }

    #[test]
    fn test_parse_empty_diff() {
        let diff = "";
        let result = parse_unified_diff(diff).unwrap();
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn test_parse_hunk_with_context() {
        let diff = r#"diff --git a/src/test.rs b/src/test.rs
--- a/src/test.rs
+++ b/src/test.rs
@@ -10,5 +10,7 @@ fn authenticate(user: String)
 fn authenticate(user: String) {
-    validate(user);
+    let result = validate(user);
+    log_attempt(user);
+    result
 }
"#;

        let result = parse_unified_diff(diff).unwrap();
        let hunk = &result[0].hunks[0];
        assert!(hunk.header.contains("fn authenticate(user: String)"));
    }
}
