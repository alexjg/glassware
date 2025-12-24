use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use tempfile::TempDir;

mod test_harness {
    use super::*;

    pub struct TestProject {
        temp_dir: TempDir,
        path: PathBuf,
    }

    impl TestProject {
        /// Create new test project with git initialized and design/src dirs
        pub fn new() -> Self {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let path = temp_dir.path().to_path_buf();

            // Initialize git repository
            Command::new("git")
                .args(["init"])
                .current_dir(&path)
                .output()
                .expect("Failed to init git repo");

            // Create standard directories
            std::fs::create_dir(path.join("design")).expect("Failed to create design dir");
            std::fs::create_dir(path.join("src")).expect("Failed to create src dir");

            Self { temp_dir, path }
        }

        /// Add a markdown file at the given path (relative to project root)
        pub fn with_markdown(self, path: &str, content: &str) -> Self {
            self.with_file(path, content)
        }

        /// Add a TypeScript file at the given path (relative to project root)
        pub fn with_typescript(self, path: &str, content: &str) -> Self {
            self.with_file(path, content)
        }

        /// Add any file with custom content
        pub fn with_file(self, path: &str, content: &str) -> Self {
            let file_path = self.path.join(path);

            // Create parent directories if needed
            if let Some(parent) = file_path.parent() {
                std::fs::create_dir_all(parent)
                    .expect(&format!("Failed to create parent directories for {}", path));
            }

            // Write content (trimmed for cleaner multiline literals)
            std::fs::write(&file_path, content.trim())
                .expect(&format!("Failed to write file {}", path));

            self
        }

        /// Run the glassware binary with no arguments
        pub fn run_glassware(self) -> TestOutput {
            self.run_glassware_with_args(&[])
        }

        /// Run glassware with custom arguments
        pub fn run_glassware_with_args(self, args: &[&str]) -> TestOutput {
            let binary_path = env!("CARGO_BIN_EXE_glassware");
            let output = Command::new(binary_path)
                .args(args)
                .current_dir(&self.path)
                .output()
                .expect("Failed to run glassware");

            TestOutput {
                _project: self,
                status: output.status,
                stdout: String::from_utf8_lossy(&output.stdout).to_string(),
                stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            }
        }

        /// Get the project path (useful for advanced scenarios)
        pub fn path(&self) -> &Path {
            &self.path
        }
    }

    pub struct TestOutput {
        // Keep project alive so temp dir isn't deleted
        _project: TestProject,
        status: ExitStatus,
        stdout: String,
        stderr: String,
    }

    impl TestOutput {
        /// Assert command succeeded (exit code 0)
        pub fn assert_success(self) -> Self {
            assert!(
                self.status.success(),
                "Expected command to succeed but it failed with exit code {:?}\nstdout: {}\nstderr: {}",
                self.status.code(),
                self.stdout,
                self.stderr
            );
            self
        }

        /// Assert command failed (non-zero exit code)
        pub fn assert_failure(self) -> Self {
            assert!(
                !self.status.success(),
                "Expected command to fail but it succeeded\nstdout: {}\nstderr: {}",
                self.stdout,
                self.stderr
            );
            self
        }

        /// Assert stdout contains the given string
        pub fn assert_stdout_contains(self, expected: &str) -> Self {
            assert!(
                self.stdout.contains(expected),
                "Expected stdout to contain '{}'\nActual stdout: {}",
                expected,
                self.stdout
            );
            self
        }

        /// Assert stderr contains the given string
        pub fn assert_stderr_contains(self, expected: &str) -> Self {
            assert!(
                self.stderr.contains(expected),
                "Expected stderr to contain '{}'\nActual stderr: {}",
                expected,
                self.stderr
            );
            self
        }

        /// Assert stdout does NOT contain the given string
        pub fn assert_stdout_not_contains(self, expected: &str) -> Self {
            assert!(
                !self.stdout.contains(expected),
                "Expected stdout to NOT contain '{}'\nActual stdout: {}",
                expected,
                self.stdout
            );
            self
        }

        /// Get stdout for custom assertions
        pub fn stdout(&self) -> &str {
            &self.stdout
        }

        /// Get stderr for custom assertions
        pub fn stderr(&self) -> &str {
            &self.stderr
        }

        /// Get exit status for custom assertions
        pub fn status(&self) -> ExitStatus {
            self.status
        }
    }
}

use test_harness::TestProject;

#[test]
fn test_list_requirements_from_markdown() {
    TestProject::new()
        .with_markdown("design/test.md", r#"
            # Test Requirements

            * First requirement <glassware type="requirement" id="test-req-001" />
            * Second requirement <glassware type="requirement" id="test-req-002" />
        "#)
        .run_glassware()
        .assert_stdout_contains("2 total")
        .assert_stdout_contains("test-req-001")
        .assert_stdout_contains("test-req-002");
}

#[test]
fn test_no_requirements_found() {
    TestProject::new()
        .with_markdown("design/empty.md", "# No requirements here")
        .run_glassware()
        .assert_stdout_contains("0 total");
}

#[test]
fn test_error_when_not_in_git_repo() {
    // Create temp dir without git initialization
    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    let temp_path = temp_dir.path();

    let binary_path = env!("CARGO_BIN_EXE_glassware");
    let output = Command::new(binary_path)
        .current_dir(temp_path)
        .output()
        .expect("Failed to run glassware");

    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        !output.status.success(),
        "Expected command to fail when not in git repo"
    );
    assert!(
        stderr.contains(".git"),
        "Expected error message about .git, got: {}",
        stderr
    );
}

#[test]
fn test_implementation_links_to_requirement() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * Must parse files <glassware type="requirement" id="req-parse" />
        "#)
        .with_typescript("src/parser.ts", r#"
            // glassware[type=implementation, id=impl-parse, requirements=req-parse]
            function parseFiles() {
                return [];
            }
        "#)
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("1 total")
        .assert_stdout_contains("1 implemented")
        .assert_stdout_contains("0 unimplemented")
        .assert_stdout_contains("All requirements are implemented");
}

#[test]
fn test_unimplemented_requirements_exit_code_1() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * First <glassware type="requirement" id="req-1" />
            * Second <glassware type="requirement" id="req-2" />
        "#)
        .run_glassware()
        .assert_failure()
        .assert_stdout_contains("2 unimplemented");
}

#[test]
fn test_partial_implementation() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * Req A <glassware type="requirement" id="req-a" />
            * Req B <glassware type="requirement" id="req-b" />
        "#)
        .with_typescript("src/impl.ts", r#"
            // glassware[type=implementation, id=impl-a, requirements=req-a]
            function implA() {}
        "#)
        .run_glassware()
        .assert_stdout_contains("2 total")
        .assert_stdout_contains("1 implemented")
        .assert_stdout_contains("1 unimplemented")
        .assert_stdout_contains("req-b");
}

#[test]
fn test_error_on_missing_requirement_reference() {
    TestProject::new()
        .with_typescript("src/orphan.ts", r#"
            // glassware[type=implementation, id=impl-orphan, requirements=non-existent-req]
            function orphan() {}
        "#)
        .run_glassware()
        .assert_failure()
        .assert_stderr_contains("non-existent-req");
}
