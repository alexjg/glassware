pub mod diff_parser;

use std::path::Path;
use std::process::Command;
use tempfile::TempDir;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum GitError {
    #[error("Invalid commitish '{commitish}': {message}")]
    InvalidCommitish { commitish: String, message: String },

    #[error("Git command failed: {message}")]
    CommandFailed { message: String },

    #[error("Git is not installed or not in PATH")]
    GitNotFound,

    #[error("Failed to extract archive: {message}")]
    ArchiveError { message: String },

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
}

/// Validate that a commitish is valid in the given repository.
pub fn validate_commitish(commitish: &str, project_root: &Path) -> Result<(), GitError> {
    let output = Command::new("git")
        .arg("rev-parse")
        .arg("--verify")
        .arg(commitish)
        .current_dir(project_root)
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                GitError::GitNotFound
            } else {
                GitError::IoError(e)
            }
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::InvalidCommitish {
            commitish: commitish.to_string(),
            message: stderr.trim().to_string(),
        });
    }

    Ok(())
}

/// Extract files from a specific commit to a temporary directory.
///
/// Uses `git archive` to extract files safely without affecting the repository state.
/// The returned TempDir will automatically clean up when dropped.
pub fn extract_commit_to_temp(commitish: &str, project_root: &Path) -> Result<TempDir, GitError> {
    // First validate the commitish
    validate_commitish(commitish, project_root)?;

    // Create a temporary directory
    let temp_dir = TempDir::new()?;
    let temp_path = temp_dir.path();

    // Use git archive to extract files
    // We use tar format and pipe to tar for extraction
    let archive_output = Command::new("git")
        .arg("archive")
        .arg("--format=tar")
        .arg(commitish)
        .current_dir(project_root)
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                GitError::GitNotFound
            } else {
                GitError::IoError(e)
            }
        })?;

    if !archive_output.status.success() {
        let stderr = String::from_utf8_lossy(&archive_output.stderr);
        return Err(GitError::CommandFailed {
            message: format!("git archive failed: {}", stderr.trim()),
        });
    }

    // Extract the tar archive to the temp directory
    let extract_result = Command::new("tar")
        .arg("-x")
        .arg("-C")
        .arg(temp_path)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(&archive_output.stdout)?;
            }
            child.wait()
        });

    match extract_result {
        Ok(status) if status.success() => Ok(temp_dir),
        Ok(_) => Err(GitError::ArchiveError {
            message: "tar extraction failed".to_string(),
        }),
        Err(e) => Err(GitError::ArchiveError {
            message: format!("Failed to run tar: {}", e),
        }),
    }
}

/// Get the unified diff from a commit to another commit or the working tree.
///
/// If `to_commit` is `None`, diffs against the working tree.
/// If `to_commit` is `Some(commit)`, diffs between the two commits.
///
/// Returns the raw unified diff output from `git diff`.
pub fn get_unified_diff(
    from_commit: &str,
    to_commit: Option<&str>,
    project_root: &Path,
) -> Result<String, GitError> {
    // Validate the from commit
    validate_commitish(from_commit, project_root)?;

    // Validate the to commit if provided
    if let Some(to) = to_commit {
        validate_commitish(to, project_root)?;
    }

    // Build git diff command
    let mut cmd = Command::new("git");
    cmd.arg("diff").arg(from_commit);

    if let Some(to) = to_commit {
        cmd.arg(to);
    }

    cmd.arg("--unified=3").current_dir(project_root);

    let output = cmd.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            GitError::GitNotFound
        } else {
            GitError::IoError(e)
        }
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError::CommandFailed {
            message: format!("git diff failed: {}", stderr.trim()),
        });
    }

    let diff_output = String::from_utf8_lossy(&output.stdout).to_string();
    Ok(diff_output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_commitish_valid() {
        // Use current directory as project root (this repo is a git repo)
        let project_root = std::env::current_dir().unwrap();

        // HEAD should always be valid
        let result = validate_commitish("HEAD", &project_root);
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_commitish_invalid() {
        let project_root = std::env::current_dir().unwrap();

        // This commitish should not exist
        let result = validate_commitish("nonexistent-branch-xyz", &project_root);
        assert!(result.is_err());

        if let Err(GitError::InvalidCommitish { commitish, .. }) = result {
            assert_eq!(commitish, "nonexistent-branch-xyz");
        } else {
            panic!("Expected InvalidCommitish error");
        }
    }

    #[test]
    fn test_extract_commit_to_temp() {
        let project_root = std::env::current_dir().unwrap();

        // Extract HEAD to temp directory
        let temp_dir = extract_commit_to_temp("HEAD", &project_root)
            .expect("Failed to extract commit");

        // Verify the temp directory exists
        assert!(temp_dir.path().exists());

        // Verify some expected files exist (Cargo.toml should be there)
        let cargo_toml = temp_dir.path().join("Cargo.toml");
        assert!(cargo_toml.exists(), "Cargo.toml should exist in extracted commit");

        // Verify it's not a git repository (no .git directory)
        let git_dir = temp_dir.path().join(".git");
        assert!(!git_dir.exists(), ".git should not exist in extracted archive");

        // TempDir will automatically clean up when dropped
    }

    #[test]
    fn test_extract_invalid_commitish() {
        let project_root = std::env::current_dir().unwrap();

        let result = extract_commit_to_temp("invalid-commit-xyz", &project_root);
        assert!(result.is_err());

        // Should fail with InvalidCommitish error
        match result {
            Err(GitError::InvalidCommitish { .. }) => {}, // Expected
            other => panic!("Expected InvalidCommitish error, got: {:?}", other),
        }
    }
}
