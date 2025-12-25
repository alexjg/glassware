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

            // Dedent content: remove common leading whitespace from all lines
            let dedented = dedent(content);
            std::fs::write(&file_path, dedented.trim())
                .expect(&format!("Failed to write file {}", path));

            self
        }
    }

    /// Remove common leading whitespace from all lines
    fn dedent(s: &str) -> String {
        let lines: Vec<&str> = s.lines().collect();

        // Find minimum indentation (excluding empty lines)
        let min_indent = lines
            .iter()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.len() - line.trim_start().len())
            .min()
            .unwrap_or(0);

        // Remove that amount of indentation from each line
        lines
            .iter()
            .map(|line| {
                if line.len() >= min_indent {
                    &line[min_indent..]
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    impl TestProject {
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

        /// Run `glassware show <id>` and parse the JSON output
        pub fn show_annotation(self, id: &str) -> AnnotationJson {
            let output = self.run_glassware_with_args(&["show", id])
                .assert_success();

            let json: serde_json::Value = serde_json::from_str(&output.stdout)
                .expect("Failed to parse JSON from show command");

            AnnotationJson {
                _output: output,
                json,
            }
        }

        /// Run `glassware diff <commitish> --format=json` and parse the JSON output
        pub fn diff_json(self, commitish: &str) -> DiffJson {
            let output = self.run_glassware_with_args(&["diff", commitish, "--format=json"])
                .assert_success();

            let json: serde_json::Value = serde_json::from_str(&output.stdout)
                .expect("Failed to parse JSON from diff command");

            DiffJson {
                _output: output,
                json,
            }
        }

        /// Get the project path (useful for advanced scenarios)
        pub fn path(&self) -> &Path {
            &self.path
        }

        /// Create a git commit with all changes
        pub fn commit(self, message: &str) -> Self {
            // Configure git user (required for commits)
            Command::new("git")
                .args(["config", "user.email", "test@example.com"])
                .current_dir(&self.path)
                .output()
                .expect("Failed to set git user email");

            Command::new("git")
                .args(["config", "user.name", "Test User"])
                .current_dir(&self.path)
                .output()
                .expect("Failed to set git user name");

            // Add all files
            let add_output = Command::new("git")
                .args(["add", "-A"])
                .current_dir(&self.path)
                .output()
                .expect("Failed to git add");

            if !add_output.status.success() {
                panic!("git add failed: {}", String::from_utf8_lossy(&add_output.stderr));
            }

            // Commit
            let commit_output = Command::new("git")
                .args(["commit", "-m", message, "--allow-empty"])
                .current_dir(&self.path)
                .output()
                .expect("Failed to git commit");

            if !commit_output.status.success() {
                panic!("git commit failed: {}", String::from_utf8_lossy(&commit_output.stderr));
            }

            self
        }
    }

    /// Wrapper for annotation JSON with helper methods
    pub struct AnnotationJson {
        _output: TestOutput,
        json: serde_json::Value,
    }

    impl AnnotationJson {
        /// Get the raw JSON value
        pub fn json(&self) -> &serde_json::Value {
            &self.json
        }

        /// Assert the annotation has the expected ID
        pub fn assert_id(self, expected: &str) -> Self {
            assert_eq!(
                self.json["id"].as_str().unwrap(),
                expected,
                "Expected annotation ID '{}', got '{}'",
                expected,
                self.json["id"]
            );
            self
        }

        /// Assert the annotation has the expected type
        pub fn assert_type(self, expected: &str) -> Self {
            assert_eq!(
                self.json["type"].as_str().unwrap(),
                expected,
                "Expected annotation type '{}', got '{}'",
                expected,
                self.json["type"]
            );
            self
        }

        /// Assert the annotation location spans the expected lines
        pub fn assert_lines(self, start: usize, end: usize) -> Self {
            assert_eq!(
                self.json["location"]["start_line"].as_u64().unwrap() as usize,
                start,
                "Expected start_line {}, got {}",
                start,
                self.json["location"]["start_line"]
            );
            assert_eq!(
                self.json["location"]["end_line"].as_u64().unwrap() as usize,
                end,
                "Expected end_line {}, got {}",
                end,
                self.json["location"]["end_line"]
            );
            self
        }

        /// Assert the annotation has the expected requirement
        pub fn assert_has_requirement(self, req_id: &str) -> Self {
            let requirements = self.json["attributes"]["requirements"]
                .as_array()
                .expect("requirements should be an array");

            assert!(
                requirements.iter().any(|r| r.as_str() == Some(req_id)),
                "Expected requirements to contain '{}', got {:?}",
                req_id,
                requirements
            );
            self
        }

        /// Assert the annotation's file path contains the expected string
        pub fn assert_file_contains(self, expected: &str) -> Self {
            let file_path = self.json["location"]["file_path"]
                .as_str()
                .expect("file_path should be a string");

            assert!(
                file_path.contains(expected),
                "Expected file_path to contain '{}', got '{}'",
                expected,
                file_path
            );
            self
        }
    }

    /// Wrapper for diff JSON with helper methods
    pub struct DiffJson {
        _output: TestOutput,
        json: serde_json::Value,
    }

    impl DiffJson {
        /// Assert that there are no changes
        pub fn assert_no_changes(self) -> Self {
            assert_eq!(
                self.json["summary"]["new_count"].as_u64().unwrap(),
                0,
                "Expected no new requirements"
            );
            assert_eq!(
                self.json["summary"]["deleted_count"].as_u64().unwrap(),
                0,
                "Expected no deleted requirements"
            );
            assert_eq!(
                self.json["summary"]["changed_count"].as_u64().unwrap(),
                0,
                "Expected no changed requirements"
            );
            self
        }

        /// Assert the number of new requirements
        pub fn assert_new_count(self, expected: usize) -> Self {
            let actual = self.json["new_requirements"].as_array().unwrap().len();
            assert_eq!(
                actual,
                expected,
                "Expected {} new requirements, got {}",
                expected,
                actual
            );
            assert_eq!(
                self.json["summary"]["new_count"].as_u64().unwrap() as usize,
                expected,
                "Summary new_count doesn't match"
            );
            self
        }

        /// Assert the number of deleted requirements
        pub fn assert_deleted_count(self, expected: usize) -> Self {
            let actual = self.json["deleted_requirements"].as_array().unwrap().len();
            assert_eq!(
                actual,
                expected,
                "Expected {} deleted requirements, got {}",
                expected,
                actual
            );
            assert_eq!(
                self.json["summary"]["deleted_count"].as_u64().unwrap() as usize,
                expected,
                "Summary deleted_count doesn't match"
            );
            self
        }

        /// Assert the number of changed requirements
        pub fn assert_changed_count(self, expected: usize) -> Self {
            let actual = self.json["changed_requirements"].as_array().unwrap().len();
            assert_eq!(
                actual,
                expected,
                "Expected {} changed requirements, got {}",
                expected,
                actual
            );
            assert_eq!(
                self.json["summary"]["changed_count"].as_u64().unwrap() as usize,
                expected,
                "Summary changed_count doesn't match"
            );
            self
        }

        /// Assert the number of unchanged requirements
        pub fn assert_unchanged_count(self, expected: usize) -> Self {
            let actual = self.json["unchanged_requirements"].as_array().unwrap().len();
            assert_eq!(
                actual,
                expected,
                "Expected {} unchanged requirements, got {}",
                expected,
                actual
            );
            assert_eq!(
                self.json["summary"]["unchanged_count"].as_u64().unwrap() as usize,
                expected,
                "Summary unchanged_count doesn't match"
            );
            self
        }

        /// Assert that a specific requirement ID is in the new requirements
        pub fn assert_has_new_requirement(self, id: &str) -> Self {
            let new_reqs = self.json["new_requirements"].as_array().unwrap();
            assert!(
                new_reqs.iter().any(|r| r["id"].as_str() == Some(id)),
                "Expected new requirements to contain '{}', got {:?}",
                id,
                new_reqs.iter().map(|r| r["id"].as_str()).collect::<Vec<_>>()
            );
            self
        }

        /// Assert that a specific requirement ID is in the deleted requirements
        pub fn assert_has_deleted_requirement(self, id: &str) -> Self {
            let deleted_reqs = self.json["deleted_requirements"].as_array().unwrap();
            assert!(
                deleted_reqs.iter().any(|r| r["id"].as_str() == Some(id)),
                "Expected deleted requirements to contain '{}', got {:?}",
                id,
                deleted_reqs.iter().map(|r| r["id"].as_str()).collect::<Vec<_>>()
            );
            self
        }

        /// Assert that a specific requirement ID is in the changed requirements
        pub fn assert_has_changed_requirement(self, id: &str) -> Self {
            let changed_reqs = self.json["changed_requirements"].as_array().unwrap();
            assert!(
                changed_reqs.iter().any(|r| r["old"]["id"].as_str() == Some(id)),
                "Expected changed requirements to contain '{}', got {:?}",
                id,
                changed_reqs.iter().map(|r| r["old"]["id"].as_str()).collect::<Vec<_>>()
            );
            self
        }

        /// Assert the number of requirements with code changes
        pub fn assert_code_changes_count(self, expected: usize) -> Self {
            let code_changes = self.json["code_changes"]
                .as_object()
                .expect("code_changes should be present");
            let actual = code_changes["requirement_changes"].as_array().unwrap().len();
            assert_eq!(
                actual,
                expected,
                "Expected {} requirements with code changes, got {}",
                expected,
                actual
            );
            self
        }

        /// Assert the number of orphaned changes
        pub fn assert_orphaned_changes_count(self, expected: usize) -> Self {
            let code_changes = self.json["code_changes"]
                .as_object()
                .expect("code_changes should be present");
            let actual = code_changes["orphaned_changes"].as_array().unwrap().len();
            assert_eq!(
                actual,
                expected,
                "Expected {} orphaned changes, got {}",
                expected,
                actual
            );
            self
        }

        /// Assert that a requirement has code changes
        pub fn assert_requirement_has_code_changes(self, req_id: &str) -> Self {
            let code_changes = self.json["code_changes"]
                .as_object()
                .expect("code_changes should be present");
            let requirement_changes = code_changes["requirement_changes"].as_array().unwrap();

            assert!(
                requirement_changes.iter().any(|rc| rc["requirement"]["id"].as_str() == Some(req_id)),
                "Expected requirement '{}' to have code changes, got {:?}",
                req_id,
                requirement_changes.iter().map(|rc| rc["requirement"]["id"].as_str()).collect::<Vec<_>>()
            );
            self
        }

        /// Assert that an implementation has code changes for a requirement
        pub fn assert_implementation_has_changes(self, req_id: &str, impl_id: &str) -> Self {
            let code_changes = self.json["code_changes"]
                .as_object()
                .expect("code_changes should be present");
            let requirement_changes = code_changes["requirement_changes"].as_array().unwrap();

            let req_change = requirement_changes
                .iter()
                .find(|rc| rc["requirement"]["id"].as_str() == Some(req_id))
                .expect(&format!("Requirement '{}' not found in code changes", req_id));

            let implementations = req_change["implementations"].as_array().unwrap();
            assert!(
                implementations.iter().any(|i| i["implementation"]["id"].as_str() == Some(impl_id)),
                "Expected implementation '{}' to have changes for requirement '{}', got {:?}",
                impl_id,
                req_id,
                implementations.iter().map(|i| i["implementation"]["id"].as_str()).collect::<Vec<_>>()
            );
            self
        }

        /// Assert that an orphaned change exists for a file
        pub fn assert_has_orphaned_change_for_file(self, file_pattern: &str) -> Self {
            let code_changes = self.json["code_changes"]
                .as_object()
                .expect("code_changes should be present");
            let orphaned = code_changes["orphaned_changes"].as_array().unwrap();

            assert!(
                orphaned.iter().any(|o| {
                    o["file_path"].as_str().map_or(false, |p| p.contains(file_pattern))
                }),
                "Expected orphaned change for file containing '{}', got {:?}",
                file_pattern,
                orphaned.iter().map(|o| o["file_path"].as_str()).collect::<Vec<_>>()
            );
            self
        }

        /// Assert that a requirement's implementation has a specific number of hunks
        pub fn assert_implementation_hunk_count(self, req_id: &str, impl_id: &str, expected: usize) -> Self {
            let code_changes = self.json["code_changes"]
                .as_object()
                .expect("code_changes should be present");
            let requirement_changes = code_changes["requirement_changes"].as_array().unwrap();

            let req_change = requirement_changes
                .iter()
                .find(|rc| rc["requirement"]["id"].as_str() == Some(req_id))
                .expect(&format!("Requirement '{}' not found in code changes", req_id));

            let implementations = req_change["implementations"].as_array().unwrap();
            let implementation = implementations
                .iter()
                .find(|i| i["implementation"]["id"].as_str() == Some(impl_id))
                .expect(&format!("Implementation '{}' not found", impl_id));

            let actual = implementation["hunks"].as_array().unwrap().len();
            assert_eq!(
                actual,
                expected,
                "Expected {} hunks for implementation '{}', got {}",
                expected,
                impl_id,
                actual
            );
            self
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
                "Expected stdout to contain '{}'\nActual stdout: {}\nStderr: {}",
                expected,
                self.stdout,
                self.stderr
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

        /// Run `glassware show <id>` and parse the JSON output
        /// This allows chaining after other assertions
        pub fn show_annotation(self, id: &str) -> AnnotationJson {
            self._project.show_annotation(id)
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

#[test]
fn test_multiple_requirements_comma_separated() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * Requirement A <glassware type="requirement" id="req-a" />
            * Requirement B <glassware type="requirement" id="req-b" />
            * Requirement C <glassware type="requirement" id="req-c" />
        "#)
        .with_typescript("src/impl.ts", r#"
            // glassware[type=implementation, id=impl-abc, requirements=req-a,req-b,req-c]
            function implementAll() {
                // Implements all three requirements
            }
        "#)
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("3 total")
        .assert_stdout_contains("3 implemented")
        .assert_stdout_contains("0 unimplemented")
        .assert_stdout_contains("All requirements are implemented");
}

#[test]
fn test_markdown_annotation_in_heading() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Important Feature <glassware type="requirement" id="req-heading" />

            Some description text here.
        "#)
        .run_glassware()
        .assert_stdout_contains("1 total")
        .assert_stdout_contains("req-heading")
        .show_annotation("req-heading")
        .assert_id("req-heading")
        .assert_type("requirement")
        .assert_file_contains("design/reqs.md")
        .assert_lines(1, 1); // Heading line only
}

#[test]
fn test_markdown_annotation_in_paragraph() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements

            The system must handle errors gracefully. <glassware type="requirement" id="req-para" />
        "#)
        .run_glassware()
        .assert_stdout_contains("1 total")
        .assert_stdout_contains("req-para")
        .show_annotation("req-para")
        .assert_id("req-para")
        .assert_type("requirement")
        .assert_file_contains("design/reqs.md")
        .assert_lines(3, 3); // Single paragraph on line 3
}

#[test]
fn test_typescript_annotation_on_function() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            * Must process data <glassware type="requirement" id="req-func" />
        "#)
        .with_typescript("src/processor.ts", r#"
            // glassware[type=implementation, id=impl-func, requirements=req-func]
            function processData(data: string): string {
                return data.toUpperCase();
            }
        "#)
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("All requirements are implemented")
        .show_annotation("impl-func")
        .assert_id("impl-func")
        .assert_type("implementation")
        .assert_has_requirement("req-func")
        .assert_file_contains("src/processor.ts")
        .assert_lines(2, 4); // Function declaration spans lines 2-4
}

#[test]
fn test_typescript_annotation_on_class() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            * Must have a Handler class <glassware type="requirement" id="req-class" />
        "#)
        .with_typescript("src/handler.ts", r#"
            // glassware[type=implementation, id=impl-class, requirements=req-class]
            class Handler {
                handle() {
                    console.log("handling");
                }
            }
        "#)
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("All requirements are implemented")
        .show_annotation("impl-class")
        .assert_id("impl-class")
        .assert_type("implementation")
        .assert_has_requirement("req-class")
        .assert_file_contains("src/handler.ts")
        .assert_lines(2, 6); // Class declaration spans lines 2-6
}

#[test]
fn test_typescript_annotation_on_variable() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            * Must export config <glassware type="requirement" id="req-var" />
        "#)
        .with_typescript("src/config.ts", r#"
            // glassware[type=implementation, id=impl-var, requirements=req-var]
            const config = {
                debug: true,
                port: 3000
            };
        "#)
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("All requirements are implemented")
        .show_annotation("impl-var")
        .assert_id("impl-var")
        .assert_type("implementation")
        .assert_has_requirement("req-var")
        .assert_file_contains("src/config.ts")
        .assert_lines(2, 5); // Variable declaration spans lines 2-5
}

#[test]
fn test_typescript_multi_line_region() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            * Must handle complex logic <glassware type="requirement" id="req-region" />
        "#)
        .with_typescript("src/logic.ts", r#"
            // glassware-begin[type=implementation, id=impl-region, requirements=req-region]
            if (condition) {
                doSomething();
            } else {
                doSomethingElse();
            }
            console.log("done");
            // glassware-end[impl-region]
        "#)
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("All requirements are implemented")
        .show_annotation("impl-region")
        .assert_id("impl-region")
        .assert_type("implementation")
        .assert_has_requirement("req-region")
        .assert_file_contains("src/logic.ts")
        .assert_lines(1, 8); // Region from glassware-begin (line 1) to glassware-end (line 8)
}

#[test]
fn test_typescript_multiple_regions() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            * Requirement 1 <glassware type="requirement" id="req-1" />
            * Requirement 2 <glassware type="requirement" id="req-2" />
        "#)
        .with_typescript("src/multi.ts", r#"
            // glassware-begin[type=implementation, id=impl-1, requirements=req-1]
            function first() {
                return 1;
            }
            // glassware-end[impl-1]

            // glassware-begin[type=implementation, id=impl-2, requirements=req-2]
            function second() {
                return 2;
            }
            // glassware-end[impl-2]
        "#)
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("All requirements are implemented");
}

#[test]
fn test_typescript_unmatched_begin() {
    TestProject::new()
        .with_typescript("src/bad.ts", r#"
            // glassware-begin[type=implementation, id=impl-bad, requirements=req-bad]
            function something() {}
            // Missing glassware-end
        "#)
        .run_glassware()
        .assert_failure()
        .assert_stderr_contains("Unmatched glassware-begin");
}

#[test]
fn test_typescript_unmatched_end() {
    TestProject::new()
        .with_typescript("src/bad.ts", r#"
            function something() {}
            // glassware-end[nonexistent-id]
        "#)
        .run_glassware()
        .assert_failure()
        .assert_stderr_contains("no matching glassware-begin");
}

#[test]
fn test_show_command_requirement() {
    let output = TestProject::new()
        .with_markdown("design/test.md", r#"
            # Test Requirements
            * First requirement <glassware type="requirement" id="show-req-001" />
        "#)
        .run_glassware_with_args(&["show", "show-req-001"])
        .assert_success();

    // Parse JSON output
    let json: serde_json::Value = serde_json::from_str(&output.stdout())
        .expect("Output should be valid JSON");

    // Verify fields
    assert_eq!(json["id"], "show-req-001");
    assert_eq!(json["type"], "requirement");
    assert!(json["location"]["file_path"].as_str().unwrap().contains("design/test.md"));
    assert!(json["location"]["start_line"].is_number());
    assert!(json["location"]["end_line"].is_number());
}

#[test]
fn test_show_command_implementation() {
    let output = TestProject::new()
        .with_markdown("design/reqs.md", r#"
            * Requirement <glassware type="requirement" id="req-x" />
        "#)
        .with_typescript("src/impl.ts", r#"
            // glassware[type=implementation, id=impl-x, requirements=req-x]
            function doSomething() {
                console.log("test");
            }
        "#)
        .run_glassware_with_args(&["show", "impl-x"])
        .assert_success();

    let json: serde_json::Value = serde_json::from_str(&output.stdout())
        .expect("Output should be valid JSON");

    assert_eq!(json["id"], "impl-x");
    assert_eq!(json["type"], "implementation");
    // Requirements should be in attributes, not a separate field
    assert_eq!(json["attributes"]["requirements"][0], "req-x");
    assert!(json["location"]["file_path"].as_str().unwrap().contains("src/impl.ts"));
}

#[test]
fn test_show_command_not_found() {
    TestProject::new()
        .with_markdown("design/test.md", r#"
            * Requirement <glassware type="requirement" id="exists" />
        "#)
        .run_glassware_with_args(&["show", "does-not-exist"])
        .assert_failure()
        .assert_stderr_contains("not found");
}

#[test]
fn test_typescript_annotation_without_statement() {
    TestProject::new()
        .with_typescript("src/bad.ts", r#"
            function validFunction() {}
            // glassware[type=implementation, id=impl-orphan, requirements=req-1]
        "#)
        .run_glassware()
        .assert_failure()
        .assert_stderr_contains("not followed by a valid statement");
}

#[test]
fn test_typescript_overlapping_regions() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            * Requirement 1 <glassware type="requirement" id="req-overlap-1" />
            * Requirement 2 <glassware type="requirement" id="req-overlap-2" />
        "#)
        .with_typescript("src/overlap.ts", r#"
            // glassware-begin[type=implementation, id=impl-outer, requirements=req-overlap-1]
            function outerFunction() {
                // glassware-begin[type=implementation, id=impl-inner, requirements=req-overlap-2]
                const x = 1;
            }
            // glassware-end[impl-outer]
            const y = 2;
            // glassware-end[impl-inner]
        "#)
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("All requirements are implemented");
}

#[test]
fn test_show_helpers() {
    TestProject::new()
        .with_markdown("design/test.md", r#"
            * Requirement <glassware type="requirement" id="req-helper" />
        "#)
        .with_typescript("src/impl.ts", r#"
            // glassware[type=implementation, id=impl-helper, requirements=req-helper]
            function doWork() {
                return 42;
            }
        "#)
        .show_annotation("impl-helper")
        .assert_id("impl-helper")
        .assert_type("implementation")
        .assert_has_requirement("req-helper")
        .assert_file_contains("src/impl.ts")
        .assert_lines(2, 4);
}

#[test]
fn test_markdown_annotation_in_table() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements Table

            | Feature | Description |
            |---------|-------------|
            | Auth | User authentication <glassware type="requirement" id="req-table" /> |
        "#)
        .run_glassware()
        .assert_stdout_contains("1 total")
        .assert_stdout_contains("req-table")
        .show_annotation("req-table")
        .assert_id("req-table")
        .assert_type("requirement")
        .assert_file_contains("design/reqs.md");
}

#[test]
fn test_markdown_annotation_in_blockquote() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements

            > Important: The system must be secure. <glassware type="requirement" id="req-quote" />
        "#)
        .run_glassware()
        .assert_stdout_contains("1 total")
        .assert_stdout_contains("req-quote")
        .show_annotation("req-quote")
        .assert_id("req-quote")
        .assert_type("requirement")
        .assert_file_contains("design/reqs.md");
}

#[test]
fn test_markdown_annotation_in_footnote() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements

            See the security requirement[^1].

            [^1]: Must implement encryption <glassware type="requirement" id="req-footnote" />
        "#)
        .run_glassware()
        .assert_stdout_contains("1 total")
        .assert_stdout_contains("req-footnote")
        .show_annotation("req-footnote")
        .assert_id("req-footnote")
        .assert_type("requirement")
        .assert_file_contains("design/reqs.md");
}

// ============================================================================
// Diff command tests
// ============================================================================

#[test]
fn test_diff_debug_commits() {
    use std::process::Command;

    let project = TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements

            * First requirement <glassware type="requirement" id="req-1" />
        "#)
        .commit("First commit");

    // Check that the file exists in HEAD
    let show_output = Command::new("git")
        .args(["show", "HEAD:design/reqs.md"])
        .current_dir(project.path())
        .output()
        .expect("Failed to run git show");

    let content = String::from_utf8_lossy(&show_output.stdout);
    assert!(content.contains("req-1"), "First commit should contain req-1");

    let project = project
        .with_markdown("design/reqs.md", r#"
            # Requirements

            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
        "#)
        .commit("Second commit");

    // Check that the file exists in HEAD
    let show_output = Command::new("git")
        .args(["show", "HEAD:design/reqs.md"])
        .current_dir(project.path())
        .output()
        .expect("Failed to run git show");

    let content = String::from_utf8_lossy(&show_output.stdout);
    assert!(content.contains("req-2"), "Second commit should contain req-2");

    // Check HEAD~1
    let show_output = Command::new("git")
        .args(["show", "HEAD~1:design/reqs.md"])
        .current_dir(project.path())
        .output()
        .expect("Failed to run git show");

    let content = String::from_utf8_lossy(&show_output.stdout);
    assert!(content.contains("req-1"), "First commit should still contain req-1");
    assert!(!content.contains("req-2"), "First commit should NOT contain req-2");
}

#[test]
fn test_diff_no_changes() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements

            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
        "#)
        .commit("Initial commit")
        .diff_json("HEAD")
        .assert_no_changes()
        .assert_unchanged_count(2);
}

#[test]
fn test_diff_new_requirement() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements

            * First requirement <glassware type="requirement" id="req-1" />
        "#)
        .commit("Initial commit")
        .with_markdown("design/reqs.md", r#"
            # Requirements

            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
        "#)
        .commit("Add req-2")
        .diff_json("HEAD~1")
        .assert_new_count(1)
        .assert_has_new_requirement("req-2")
        .assert_deleted_count(0)
        .assert_changed_count(0)
        .assert_unchanged_count(1);
}

#[test]
fn test_diff_deleted_requirement() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements

            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
        "#)
        .commit("Initial commit")
        .with_markdown("design/reqs.md", r#"
            # Requirements

            * First requirement <glassware type="requirement" id="req-1" />
        "#)
        .commit("Delete req-2")
        .diff_json("HEAD~1")
        .assert_new_count(0)
        .assert_deleted_count(1)
        .assert_has_deleted_requirement("req-2")
        .assert_changed_count(0)
        .assert_unchanged_count(1);
}

#[test]
fn test_diff_changed_requirement() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements

            * First requirement <glassware type="requirement" id="req-1" />
        "#)
        .commit("Initial commit")
        .with_markdown("design/reqs.md", r#"
            # Requirements

            Some text here.

            * First requirement <glassware type="requirement" id="req-1" />
        "#)
        .commit("Change req-1 location")
        .diff_json("HEAD~1")
        .assert_new_count(0)
        .assert_deleted_count(0)
        .assert_changed_count(1)
        .assert_has_changed_requirement("req-1")
        .assert_unchanged_count(0);
}

#[test]
fn test_diff_with_invalid_commitish() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements

            * First requirement <glassware type="requirement" id="req-1" />
        "#)
        .commit("Initial commit")
        .run_glassware_with_args(&["diff", "nonexistent-commit"])
        .assert_failure()
        .assert_stderr_contains("Invalid commitish");
}

#[test]
fn test_diff_summary() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements

            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
            * Third requirement <glassware type="requirement" id="req-3" />
        "#)
        .commit("Initial commit")
        .with_markdown("design/reqs.md", r#"
            # Requirements

            More text here.

            * First requirement <glassware type="requirement" id="req-1" />
            * Third requirement <glassware type="requirement" id="req-3" />
            * Fourth requirement <glassware type="requirement" id="req-4" />
        "#)
        .commit("Multiple changes")
        .diff_json("HEAD~1")
        .assert_new_count(1)
        .assert_has_new_requirement("req-4")
        .assert_deleted_count(1)
        .assert_has_deleted_requirement("req-2")
        .assert_changed_count(2)  // req-1 and req-3 both moved
        .assert_has_changed_requirement("req-1")
        .assert_has_changed_requirement("req-3")
        .assert_unchanged_count(0);
}

// ============================================================================
// Code Change Mapping Tests
// ============================================================================

#[test]
fn test_code_change_one_requirement() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-1" />
        "#)
        .with_typescript("src/auth.ts", r#"
            // glassware[type=implementation, id=impl-1, requirements=req-1]
            function authenticate(user: string) {
                return validateUser(user);
            }
        "#)
        .commit("Initial implementation")
        .with_typescript("src/auth.ts", r#"
            // glassware[type=implementation, id=impl-1, requirements=req-1]
            function authenticate(user: string) {
                const validated = validateUser(user);
                logAuthAttempt(user);
                return validated;
            }
        "#)
        .commit("Add logging to auth")
        .diff_json("HEAD~1")
        .assert_code_changes_count(1)
        .assert_requirement_has_code_changes("req-1")
        .assert_implementation_has_changes("req-1", "impl-1")
        .assert_orphaned_changes_count(0);
}

#[test]
fn test_code_change_multiple_requirements() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-auth" />
            * Logging requirement <glassware type="requirement" id="req-log" />
        "#)
        .with_typescript("src/auth.ts", r#"
            // glassware[type=implementation, id=impl-auth, requirements=req-auth]
            function authenticate(user: string) {
                return validateUser(user);
            }
        "#)
        .with_typescript("src/logger.ts", r#"
            // glassware[type=implementation, id=impl-log, requirements=req-log]
            function log(message: string) {
                console.log(message);
            }
        "#)
        .commit("Initial implementation")
        .with_typescript("src/auth.ts", r#"
            // glassware[type=implementation, id=impl-auth, requirements=req-auth]
            function authenticate(user: string) {
                const result = validateUser(user);
                return result;
            }
        "#)
        .with_typescript("src/logger.ts", r#"
            // glassware[type=implementation, id=impl-log, requirements=req-log]
            function log(message: string) {
                const timestamp = new Date().toISOString();
                console.log(`[${timestamp}] ${message}`);
            }
        "#)
        .commit("Update both modules")
        .diff_json("HEAD~1")
        .assert_code_changes_count(2)
        .assert_requirement_has_code_changes("req-auth")
        .assert_requirement_has_code_changes("req-log")
        .assert_implementation_has_changes("req-auth", "impl-auth")
        .assert_implementation_has_changes("req-log", "impl-log")
        .assert_orphaned_changes_count(0);
}

#[test]
fn test_orphaned_code_changes() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-1" />
        "#)
        .with_typescript("src/auth.ts", r#"
            // glassware[type=implementation, id=impl-1, requirements=req-1]
            function authenticate(user: string) {
                return validateUser(user);
            }
        "#)
        .with_typescript("src/utils.ts", r#"
            function helperFunction() {
                return 42;
            }
        "#)
        .commit("Initial implementation")
        .with_typescript("src/utils.ts", r#"
            function helperFunction() {
                const value = 42;
                return value;
            }
        "#)
        .commit("Modify orphaned code")
        .diff_json("HEAD~1")
        .assert_code_changes_count(0)  // No requirements have code changes
        .assert_orphaned_changes_count(1)
        .assert_has_orphaned_change_for_file("src/utils.ts");
}

#[test]
fn test_mixed_requirement_and_code_changes() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * Original requirement <glassware type="requirement" id="req-1" />
        "#)
        .with_typescript("src/code.ts", r#"
            // glassware[type=implementation, id=impl-1, requirements=req-1]
            function doSomething() {
                return true;
            }
        "#)
        .commit("Initial version")
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * Original requirement <glassware type="requirement" id="req-1" />
            * New requirement <glassware type="requirement" id="req-2" />
        "#)
        .with_typescript("src/code.ts", r#"
            // glassware[type=implementation, id=impl-1, requirements=req-1]
            function doSomething() {
                const result = true;
                return result;
            }
        "#)
        .commit("Add new requirement and update code")
        .diff_json("HEAD~1")
        .assert_new_count(1)
        .assert_has_new_requirement("req-2")
        .assert_code_changes_count(1)
        .assert_requirement_has_code_changes("req-1")
        .assert_implementation_has_changes("req-1", "impl-1")
        .assert_orphaned_changes_count(0);
}

#[test]
fn test_multiple_implementations_one_requirement() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * Database requirement <glassware type="requirement" id="req-db" />
        "#)
        .with_typescript("src/db.ts", r#"
            // glassware[type=implementation, id=impl-connect, requirements=req-db]
            function connect() {
                return createConnection();
            }

            // glassware[type=implementation, id=impl-query, requirements=req-db]
            function query(sql: string) {
                return executeQuery(sql);
            }
        "#)
        .commit("Initial implementation")
        .with_typescript("src/db.ts", r#"
            // glassware[type=implementation, id=impl-connect, requirements=req-db]
            function connect() {
                const conn = createConnection();
                return conn;
            }

            // glassware[type=implementation, id=impl-query, requirements=req-db]
            function query(sql: string) {
                const result = executeQuery(sql);
                return result;
            }
        "#)
        .commit("Update db module")
        .diff_json("HEAD~1")
        .assert_code_changes_count(1)
        .assert_requirement_has_code_changes("req-db")
        .assert_implementation_has_changes("req-db", "impl-connect")
        .assert_implementation_has_changes("req-db", "impl-query")
        .assert_orphaned_changes_count(0);
}

#[test]
fn test_one_implementation_multiple_requirements() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-auth" />
            * Logging requirement <glassware type="requirement" id="req-log" />
        "#)
        .with_typescript("src/auth.ts", r#"
            // glassware[type=implementation, id=impl-1, requirements=req-auth,req-log]
            function authenticate(user: string) {
                return validateUser(user);
            }
        "#)
        .commit("Initial implementation")
        .with_typescript("src/auth.ts", r#"
            // glassware[type=implementation, id=impl-1, requirements=req-auth,req-log]
            function authenticate(user: string) {
                const result = validateUser(user);
                return result;
            }
        "#)
        .commit("Update auth")
        .diff_json("HEAD~1")
        .assert_code_changes_count(2)  // Both requirements affected
        .assert_requirement_has_code_changes("req-auth")
        .assert_requirement_has_code_changes("req-log")
        .assert_implementation_has_changes("req-auth", "impl-1")
        .assert_implementation_has_changes("req-log", "impl-1")
        .assert_orphaned_changes_count(0);
}

#[test]
fn test_code_change_outside_implementation() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * Feature requirement <glassware type="requirement" id="req-1" />
        "#)
        .with_typescript("src/code.ts", r#"
            function helperFunction() {
                return 1;
            }

            // glassware[type=implementation, id=impl-1, requirements=req-1]
            function mainFunction() {
                return helperFunction();
            }
        "#)
        .commit("Initial implementation")
        .with_typescript("src/code.ts", r#"
            function helperFunction() {
                const value = 1;
                return value;
            }

            // glassware[type=implementation, id=impl-1, requirements=req-1]
            function mainFunction() {
                return helperFunction();
            }
        "#)
        .commit("Modify helper function")
        .diff_json("HEAD~1")
        .assert_code_changes_count(0)  // Change is outside implementation region
        .assert_orphaned_changes_count(1)
        .assert_has_orphaned_change_for_file("src/code.ts");
}

#[test]
fn test_code_change_with_multi_line_region() {
    TestProject::new()
        .with_markdown("design/reqs.md", r#"
            # Requirements
            * Complex logic requirement <glassware type="requirement" id="req-1" />
        "#)
        .with_typescript("src/logic.ts", r#"
            // glassware-begin[type=implementation, id=impl-region, requirements=req-1]
            if (condition) {
                doSomething();
            } else {
                doSomethingElse();
            }
            // glassware-end[impl-region]
        "#)
        .commit("Initial implementation")
        .with_typescript("src/logic.ts", r#"
            // glassware-begin[type=implementation, id=impl-region, requirements=req-1]
            if (condition) {
                doSomething();
                logAction("something");
            } else {
                doSomethingElse();
            }
            // glassware-end[impl-region]
        "#)
        .commit("Add logging to logic")
        .diff_json("HEAD~1")
        .assert_code_changes_count(1)
        .assert_requirement_has_code_changes("req-1")
        .assert_implementation_has_changes("req-1", "impl-region")
        .assert_orphaned_changes_count(0);
}

// ============================================================================
// File Discovery and .gitignore Tests
// ============================================================================

#[test]
fn test_files_in_nested_directories() {
    // Test that we can find files in any directory structure
    TestProject::new()
        .with_markdown("docs/requirements.md", r#"
            # Requirements
            * Requirement 1 <glassware type="requirement" id="req-1" />
        "#)
        .with_markdown("specs/features/auth.md", r#"
            # Auth Spec
            * Auth requirement <glassware type="requirement" id="req-2" />
        "#)
        .with_typescript("lib/auth.ts", r#"
            // glassware[type=implementation, id=impl-1, requirements=req-2]
            function authenticate() {}
        "#)
        .with_typescript("packages/core/index.ts", r#"
            // glassware[type=implementation, id=impl-2, requirements=req-1]
            export const version = "1.0.0";
        "#)
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("2 total")
        .assert_stdout_contains("All requirements are implemented");
}

#[test]
fn test_gitignore_excludes_directory() {
    // Test that .gitignore excludes entire directories
    TestProject::new()
        .with_file(".gitignore", "node_modules/\n")
        .with_markdown("docs/reqs.md", r#"
            # Requirements
            * Requirement 1 <glassware type="requirement" id="req-1" />
        "#)
        .with_typescript("src/app.ts", r#"
            // glassware[type=implementation, id=impl-1, requirements=req-1]
            function main() {}
        "#)
        // Create a file in node_modules with a requirement annotation
        .with_markdown("node_modules/some-package/README.md", r#"
            # Should be ignored
            * This should not be found <glassware type="requirement" id="req-ignored" />
        "#)
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("1 total")  // Only req-1, not req-ignored
        .assert_stdout_contains("All requirements are implemented");
}

#[test]
fn test_gitignore_excludes_specific_files() {
    // Test that .gitignore can exclude specific file patterns
    TestProject::new()
        .with_file(".gitignore", "*.tmp.md\n*.draft.ts\n")
        .with_markdown("docs/reqs.md", r#"
            # Requirements
            * Requirement 1 <glassware type="requirement" id="req-1" />
        "#)
        .with_markdown("docs/draft.tmp.md", r#"
            # Draft (should be ignored)
            * Draft requirement <glassware type="requirement" id="req-draft" />
        "#)
        .with_typescript("src/app.ts", r#"
            // glassware[type=implementation, id=impl-1, requirements=req-1]
            function main() {}
        "#)
        .with_typescript("src/experimental.draft.ts", r#"
            // glassware[type=implementation, id=impl-draft, requirements=req-draft]
            function experimental() {}
        "#)
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("1 total")  // Only req-1
        .assert_stdout_contains("All requirements are implemented");
}

#[test]
fn test_nested_gitignore_files() {
    // Test that nested .gitignore files are respected
    TestProject::new()
        .with_file(".gitignore", "build/\n")
        .with_file("packages/.gitignore", "*.test.ts\n")
        .with_markdown("docs/reqs.md", r#"
            # Requirements
            * Requirement 1 <glassware type="requirement" id="req-1" />
            * Requirement 2 <glassware type="requirement" id="req-2" />
        "#)
        .with_typescript("packages/app.ts", r#"
            // glassware[type=implementation, id=impl-1, requirements=req-1]
            function main() {}
        "#)
        .with_typescript("packages/app.test.ts", r#"
            // This should be ignored by packages/.gitignore
            // glassware[type=implementation, id=impl-test, requirements=req-2]
            function test() {}
        "#)
        .with_markdown("build/docs.md", r#"
            # Build docs (should be ignored)
            * Build requirement <glassware type="requirement" id="req-build" />
        "#)
        .run_glassware()
        .assert_failure()  // Exit code 1 because of unimplemented requirement
        .assert_stdout_contains("2 total")  // req-1 and req-2
        .assert_stdout_contains("1 unimplemented");  // req-2 has no implementation (impl-test is ignored)
}

#[test]
fn test_respects_git_excluded_files() {
    // Test that files are found regardless of directory names
    // (as long as they're not in .gitignore)
    TestProject::new()
        .with_markdown("random/deep/nested/path/spec.md", r#"
            # Deeply nested spec
            * Deep requirement <glassware type="requirement" id="req-deep" />
        "#)
        .with_typescript("another/path/code.ts", r#"
            // glassware[type=implementation, id=impl-deep, requirements=req-deep]
            function deepCode() {}
        "#)
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("1 total")
        .assert_stdout_contains("All requirements are implemented");
}
