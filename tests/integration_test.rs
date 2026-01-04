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

            // Create default glassware.toml
            let config_content = r#"node_types = ["requirement", "implementation"]

[edge_types.implements]
attribute = "requirements"
from = "implementation"
to = "requirement"

[queries.unmet-requirements]
filter = "type:requirement AND NOT exists(incoming.implements)"

[queries.reqs]
filter = "type:requirement"

[queries.impls]
filter = "type:implementation"

[queries.impls-grouped]
filter = "type:implementation"
group_by = "outgoing.implements"
"#;
            std::fs::write(path.join("glassware.toml"), config_content)
                .expect("Failed to create glassware.toml");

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

        /// Override the default glassware.toml with custom content
        pub fn with_config(self, content: &str) -> Self {
            let dedented = dedent(content);
            std::fs::write(self.path.join("glassware.toml"), dedented.trim())
                .expect("Failed to write glassware.toml");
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
        /// Run the glassware binary with `query unmet-requirements` to check for unimplemented requirements
        pub fn run_glassware(self) -> TestOutput {
            self.run_glassware_with_args(&["query", "unmet-requirements"])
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
            let output = self.run_glassware_with_args(&["show", id]).assert_success();

            let json: serde_json::Value = serde_json::from_str(&output.stdout)
                .expect("Failed to parse JSON from show command");

            AnnotationJson {
                _output: output,
                json,
            }
        }

        /// Run `glassware diff <query_name> --from <commitish>` and return the text output
        /// Note: diff returns exit code 1 when changes are found, 0 when no changes
        pub fn diff_text(self, query_name: &str, from: &str) -> String {
            let output = self.run_glassware_with_args(&["diff", query_name, "--from", from]);
            // Don't assert success - diff returns 1 when changes found
            output.stdout
        }

        /// Run `glassware diff <query_name> --from <commitish> --format=json` and parse the JSON output
        /// Note: diff returns exit code 1 when changes are found, 0 when no changes
        pub fn diff_json(self, query_name: &str, from: &str) -> DiffJson {
            let output = self.run_glassware_with_args(&["diff", query_name, "--from", from, "--format", "json"]);
            // Don't assert success - diff returns 1 when changes found

            let json: serde_json::Value = serde_json::from_str(&output.stdout)
                .expect("Failed to parse JSON from diff command");

            DiffJson {
                _output: output,
                json,
            }
        }

        /// Run `glassware query <name>` and return the text output
        pub fn query_text(self, name: &str) -> TestOutput {
            self.run_glassware_with_args(&["query", name])
        }

        /// Run `glassware query <name> --format=json` and parse the JSON output
        pub fn query_json(self, name: &str) -> QueryJson {
            let output = self
                .run_glassware_with_args(&["query", name, "--format", "json"])
                .assert_success();

            let json: serde_json::Value = serde_json::from_str(&output.stdout)
                .expect("Failed to parse JSON from query command");

            QueryJson {
                _output: output,
                json,
            }
        }

        /// Run `glassware query <name> --group-by <path> --format=json` and parse the JSON output
        pub fn query_grouped_json(self, name: &str, group_by: &str) -> GroupedQueryJson {
            let output = self
                .run_glassware_with_args(&["query", name, "--group-by", group_by, "--format", "json"])
                .assert_success();

            let json: serde_json::Value = serde_json::from_str(&output.stdout)
                .expect("Failed to parse JSON from grouped query command");

            GroupedQueryJson {
                _output: output,
                json,
            }
        }

        /// Run `glassware query <name> --group-by <path> --group-mode <mode> --format=json` and parse the JSON output
        pub fn query_grouped_json_with_mode(self, name: &str, group_by: &str, group_mode: &str) -> GroupedQueryJson {
            let output = self
                .run_glassware_with_args(&["query", name, "--group-by", group_by, "--group-mode", group_mode, "--format", "json"])
                .assert_success();

            let json: serde_json::Value = serde_json::from_str(&output.stdout)
                .expect("Failed to parse JSON from grouped query command");

            GroupedQueryJson {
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
                panic!(
                    "git add failed: {}",
                    String::from_utf8_lossy(&add_output.stderr)
                );
            }

            // Commit
            let commit_output = Command::new("git")
                .args(["commit", "-m", message, "--allow-empty"])
                .current_dir(&self.path)
                .output()
                .expect("Failed to git commit");

            if !commit_output.status.success() {
                panic!(
                    "git commit failed: {}",
                    String::from_utf8_lossy(&commit_output.stderr)
                );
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
        /// Assert the query name in the response
        pub fn assert_query_name(self, expected: &str) -> Self {
            assert_eq!(
                self.json["query"].as_str().unwrap(),
                expected,
                "Expected query name '{}', got '{}'",
                expected,
                self.json["query"]
            );
            self
        }

        /// Assert there are no changes (no groups and no orphaned)
        pub fn assert_no_changes(self) -> Self {
            let has_groups = self.json.get("groups").map_or(false, |g| {
                g.as_array().map_or(false, |a| !a.is_empty())
            });
            let has_changes = self.json.get("changes").map_or(false, |c| {
                c.as_array().map_or(false, |a| !a.is_empty())
            });
            let has_orphaned = self.json["orphaned"]
                .as_array()
                .map_or(false, |a| !a.is_empty());

            assert!(
                !has_groups && !has_changes && !has_orphaned,
                "Expected no changes, but found groups: {}, changes: {}, orphaned: {}",
                has_groups,
                has_changes,
                has_orphaned
            );
            self
        }

        /// Assert the number of groups (when query has group_by)
        pub fn assert_group_count(self, expected: usize) -> Self {
            let groups = self.json["groups"]
                .as_array()
                .expect("Expected 'groups' array in response");
            assert_eq!(
                groups.len(),
                expected,
                "Expected {} groups, got {}",
                expected,
                groups.len()
            );
            self
        }

        /// Assert the number of flat changes (when query has no group_by)
        pub fn assert_changes_count(self, expected: usize) -> Self {
            let changes = self.json["changes"]
                .as_array()
                .expect("Expected 'changes' array in response");
            assert_eq!(
                changes.len(),
                expected,
                "Expected {} changes, got {}",
                expected,
                changes.len()
            );
            self
        }

        /// Assert that a group with the given key ID exists
        pub fn assert_has_group(self, key_id: &str) -> Self {
            let groups = self.json["groups"]
                .as_array()
                .expect("Expected 'groups' array");
            assert!(
                groups
                    .iter()
                    .any(|g| g["key"]["id"].as_str() == Some(key_id)),
                "Expected group with key '{}', got {:?}",
                key_id,
                groups
                    .iter()
                    .map(|g| g["key"]["id"].as_str())
                    .collect::<Vec<_>>()
            );
            self
        }

        /// Assert a group has a specific number of changes
        pub fn assert_group_has_changes(self, key_id: &str, expected: usize) -> Self {
            let groups = self.json["groups"]
                .as_array()
                .expect("Expected 'groups' array");
            let group = groups
                .iter()
                .find(|g| g["key"]["id"].as_str() == Some(key_id))
                .expect(&format!("Group with key '{}' not found", key_id));
            let changes = group["changes"].as_array().unwrap();
            assert_eq!(
                changes.len(),
                expected,
                "Expected {} changes in group '{}', got {}",
                expected,
                key_id,
                changes.len()
            );
            self
        }

        /// Assert that a change for the given node ID exists
        pub fn assert_has_change(self, node_id: &str) -> Self {
            let has_in_groups = self.json.get("groups").map_or(false, |groups| {
                groups.as_array().map_or(false, |arr| {
                    arr.iter().any(|g| {
                        g["changes"]
                            .as_array()
                            .map_or(false, |changes| {
                                changes.iter().any(|c| c["id"].as_str() == Some(node_id))
                            })
                    })
                })
            });
            let has_in_changes = self.json.get("changes").map_or(false, |changes| {
                changes
                    .as_array()
                    .map_or(false, |arr| arr.iter().any(|c| c["id"].as_str() == Some(node_id)))
            });

            assert!(
                has_in_groups || has_in_changes,
                "Expected change for node '{}' not found",
                node_id
            );
            self
        }

        /// Assert the number of orphaned changes
        pub fn assert_orphaned_count(self, expected: usize) -> Self {
            let orphaned = self.json["orphaned"]
                .as_array()
                .expect("Expected 'orphaned' array");
            assert_eq!(
                orphaned.len(),
                expected,
                "Expected {} orphaned changes, got {}",
                expected,
                orphaned.len()
            );
            self
        }

        /// Assert that an orphaned change exists for a file
        pub fn assert_has_orphaned_file(self, file_pattern: &str) -> Self {
            let orphaned = self.json["orphaned"]
                .as_array()
                .expect("Expected 'orphaned' array");
            assert!(
                orphaned.iter().any(|o| {
                    o["file"]
                        .as_str()
                        .map_or(false, |p| p.contains(file_pattern))
                }),
                "Expected orphaned change for file containing '{}', got {:?}",
                file_pattern,
                orphaned
                    .iter()
                    .map(|o| o["file"].as_str())
                    .collect::<Vec<_>>()
            );
            self
        }

        /// Get the total number of changes across all groups
        pub fn total_changes(&self) -> usize {
            if let Some(groups) = self.json.get("groups").and_then(|g| g.as_array()) {
                groups
                    .iter()
                    .map(|g| g["changes"].as_array().map_or(0, |c| c.len()))
                    .sum()
            } else if let Some(changes) = self.json.get("changes").and_then(|c| c.as_array()) {
                changes.len()
            } else {
                0
            }
        }
    }

    /// Wrapper for query JSON with helper methods
    pub struct QueryJson {
        _output: TestOutput,
        json: serde_json::Value,
    }

    impl QueryJson {
        /// Assert the query name in the response
        pub fn assert_query_name(self, expected: &str) -> Self {
            assert_eq!(
                self.json["query"].as_str().unwrap(),
                expected,
                "Expected query name '{}', got '{}'",
                expected,
                self.json["query"]
            );
            self
        }

        /// Assert the number of results
        pub fn assert_count(self, expected: usize) -> Self {
            let actual = self.json["count"].as_u64().unwrap() as usize;
            assert_eq!(
                actual, expected,
                "Expected {} results, got {}",
                expected, actual
            );
            // Also verify nodes array length matches
            let nodes_len = self.json["nodes"].as_array().unwrap().len();
            assert_eq!(
                nodes_len, expected,
                "Nodes array length {} doesn't match count {}",
                nodes_len, expected
            );
            self
        }

        /// Assert that results contain a node with the given ID
        pub fn assert_has_node(self, id: &str) -> Self {
            let nodes = self.json["nodes"].as_array().unwrap();
            assert!(
                nodes.iter().any(|n| n["id"].as_str() == Some(id)),
                "Expected results to contain node '{}', got {:?}",
                id,
                nodes
                    .iter()
                    .map(|n| n["id"].as_str())
                    .collect::<Vec<_>>()
            );
            self
        }

        /// Assert that results do NOT contain a node with the given ID
        pub fn assert_not_has_node(self, id: &str) -> Self {
            let nodes = self.json["nodes"].as_array().unwrap();
            assert!(
                !nodes.iter().any(|n| n["id"].as_str() == Some(id)),
                "Expected results to NOT contain node '{}', but it was found",
                id
            );
            self
        }

        /// Assert a node has the expected type
        pub fn assert_node_type(self, id: &str, expected_type: &str) -> Self {
            let nodes = self.json["nodes"].as_array().unwrap();
            let node = nodes
                .iter()
                .find(|n| n["id"].as_str() == Some(id))
                .expect(&format!("Node '{}' not found", id));
            assert_eq!(
                node["type"].as_str().unwrap(),
                expected_type,
                "Expected node '{}' to have type '{}', got '{}'",
                id,
                expected_type,
                node["type"]
            );
            self
        }

        /// Assert a node's file path contains the given pattern
        pub fn assert_node_file_contains(self, id: &str, pattern: &str) -> Self {
            let nodes = self.json["nodes"].as_array().unwrap();
            let node = nodes
                .iter()
                .find(|n| n["id"].as_str() == Some(id))
                .expect(&format!("Node '{}' not found", id));
            let file = node["file"].as_str().unwrap();
            assert!(
                file.contains(pattern),
                "Expected node '{}' file '{}' to contain '{}'",
                id,
                file,
                pattern
            );
            self
        }

        /// Assert a node's text field contains the given pattern
        pub fn assert_node_text_contains(self, id: &str, pattern: &str) -> Self {
            let nodes = self.json["nodes"].as_array().unwrap();
            let node = nodes
                .iter()
                .find(|n| n["id"].as_str() == Some(id))
                .expect(&format!("Node '{}' not found", id));
            let text = node["text"]
                .as_str()
                .expect(&format!("Node '{}' has no text field", id));
            assert!(
                text.contains(pattern),
                "Expected node '{}' text to contain '{}', got '{}'",
                id,
                pattern,
                text
            );
            self
        }

        /// Assert a node has a text field (is not null/missing)
        pub fn assert_node_has_text(self, id: &str) -> Self {
            let nodes = self.json["nodes"].as_array().unwrap();
            let node = nodes
                .iter()
                .find(|n| n["id"].as_str() == Some(id))
                .expect(&format!("Node '{}' not found", id));
            assert!(
                node.get("text").is_some() && !node["text"].is_null(),
                "Expected node '{}' to have text field",
                id
            );
            self
        }

        /// Assert a node's line number
        pub fn assert_node_line(self, id: &str, expected_line: usize) -> Self {
            let nodes = self.json["nodes"].as_array().unwrap();
            let node = nodes
                .iter()
                .find(|n| n["id"].as_str() == Some(id))
                .expect(&format!("Node '{}' not found", id));
            let actual = node["line"].as_u64().unwrap() as usize;
            assert_eq!(
                actual, expected_line,
                "Expected node '{}' to be on line {}, got {}",
                id, expected_line, actual
            );
            self
        }

        /// Get the raw JSON for custom assertions
        pub fn json(&self) -> &serde_json::Value {
            &self.json
        }
    }

    /// Wrapper for grouped query JSON with helper methods
    pub struct GroupedQueryJson {
        _output: TestOutput,
        json: serde_json::Value,
    }

    impl GroupedQueryJson {
        /// Assert the query name in the response
        pub fn assert_query_name(self, expected: &str) -> Self {
            assert_eq!(
                self.json["query"].as_str().unwrap(),
                expected,
                "Expected query name '{}', got '{}'",
                expected,
                self.json["query"]
            );
            self
        }

        /// Assert the group_by field in the response
        pub fn assert_group_by(self, expected: &str) -> Self {
            assert_eq!(
                self.json["group_by"].as_str().unwrap(),
                expected,
                "Expected group_by '{}', got '{}'",
                expected,
                self.json["group_by"]
            );
            self
        }

        /// Assert the total count of results
        pub fn assert_total_count(self, expected: usize) -> Self {
            let actual = self.json["total_count"].as_u64().unwrap() as usize;
            assert_eq!(
                actual, expected,
                "Expected total_count {}, got {}",
                expected, actual
            );
            self
        }

        /// Assert the number of groups
        pub fn assert_group_count(self, expected: usize) -> Self {
            let groups = self.json["groups"].as_array().unwrap();
            assert_eq!(
                groups.len(),
                expected,
                "Expected {} groups, got {}",
                expected,
                groups.len()
            );
            self
        }

        /// Assert a group with the given key ID exists and has the expected member count
        pub fn assert_group_has_members(self, key_id: &str, expected_count: usize) -> Self {
            let groups = self.json["groups"].as_array().unwrap();
            let group = groups
                .iter()
                .find(|g| {
                    g["key"]
                        .as_object()
                        .and_then(|k| k["id"].as_str())
                        == Some(key_id)
                })
                .expect(&format!("Group with key '{}' not found", key_id));

            let actual = group["count"].as_u64().unwrap() as usize;
            assert_eq!(
                actual, expected_count,
                "Expected group '{}' to have {} members, got {}",
                key_id, expected_count, actual
            );

            let nodes_len = group["nodes"].as_array().unwrap().len();
            assert_eq!(
                nodes_len, expected_count,
                "Group '{}' nodes array length {} doesn't match count {}",
                key_id, nodes_len, expected_count
            );
            self
        }

        /// Assert a group contains a specific member node
        pub fn assert_group_contains_member(self, key_id: &str, member_id: &str) -> Self {
            let groups = self.json["groups"].as_array().unwrap();
            let group = groups
                .iter()
                .find(|g| {
                    g["key"]
                        .as_object()
                        .and_then(|k| k["id"].as_str())
                        == Some(key_id)
                })
                .expect(&format!("Group with key '{}' not found", key_id));

            let nodes = group["nodes"].as_array().unwrap();
            assert!(
                nodes.iter().any(|n| n["id"].as_str() == Some(member_id)),
                "Expected group '{}' to contain member '{}', members: {:?}",
                key_id,
                member_id,
                nodes.iter().map(|n| n["id"].as_str()).collect::<Vec<_>>()
            );
            self
        }

        /// Assert there is an ungrouped group (key is null)
        pub fn assert_has_ungrouped(self, expected_count: usize) -> Self {
            let groups = self.json["groups"].as_array().unwrap();
            let ungrouped = groups
                .iter()
                .find(|g| g["key"].is_null())
                .expect("Expected an ungrouped group (key: null)");

            let actual = ungrouped["count"].as_u64().unwrap() as usize;
            assert_eq!(
                actual, expected_count,
                "Expected ungrouped to have {} members, got {}",
                expected_count, actual
            );
            self
        }

        /// Get the raw JSON for custom assertions
        pub fn json(&self) -> &serde_json::Value {
            &self.json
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
    // With no implementations, all requirements are unmet
    TestProject::new()
        .with_markdown(
            "design/test.md",
            r#"
            # Test Requirements

            * First requirement <glassware type="requirement" id="test-req-001" />
            * Second requirement <glassware type="requirement" id="test-req-002" />
        "#,
        )
        .run_glassware()
        .assert_stdout_contains("2 result")
        .assert_stdout_contains("test-req-001")
        .assert_stdout_contains("test-req-002");
}

#[test]
fn test_no_requirements_found() {
    TestProject::new()
        .with_markdown("design/empty.md", "# No requirements here")
        .run_glassware()
        .assert_stdout_contains("No results");
}

#[test]
fn test_error_when_not_in_git_repo() {
    // Create temp dir without git initialization or glassware.toml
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
        "Expected command to fail when not in a glassware project"
    );
    assert!(
        stderr.contains("glassware.toml"),
        "Expected error message about glassware.toml, got: {}",
        stderr
    );
}

#[test]
fn test_implementation_links_to_requirement() {
    // When requirement is implemented, query unmet returns no results
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * Must parse files <glassware type="requirement" id="req-parse" />
        "#,
        )
        .with_typescript(
            "src/parser.ts",
            r#"
            // glassware[type="implementation", id="impl-parse", requirements="req-parse"]
            function parseFiles() {
                return [];
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results");
}

#[test]
fn test_unimplemented_requirements_shown() {
    // Query unmet shows unimplemented requirements
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First <glassware type="requirement" id="req-1" />
            * Second <glassware type="requirement" id="req-2" />
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("2 result")
        .assert_stdout_contains("req-1")
        .assert_stdout_contains("req-2");
}

#[test]
fn test_partial_implementation() {
    // Query unmet only shows the unimplemented requirement (req-b)
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * Req A <glassware type="requirement" id="req-a" />
            * Req B <glassware type="requirement" id="req-b" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-a", requirements="req-a"]
            function implA() {}
        "#,
        )
        .run_glassware()
        .assert_stdout_contains("1 result")
        .assert_stdout_contains("req-b");
}

#[test]
fn test_error_on_missing_requirement_reference() {
    TestProject::new()
        .with_typescript(
            "src/orphan.ts",
            r#"
            // glassware[type="implementation", id="impl-orphan", requirements="non-existent-req"]
            function orphan() {}
        "#,
        )
        .run_glassware()
        .assert_failure()
        .assert_stderr_contains("non-existent-req");
}

#[test]
fn test_multiple_requirements_comma_separated() {
    // All requirements implemented, so query unmet returns no results
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * Requirement A <glassware type="requirement" id="req-a" />
            * Requirement B <glassware type="requirement" id="req-b" />
            * Requirement C <glassware type="requirement" id="req-c" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-abc", requirements="req-a,req-b,req-c"]
            function implementAll() {
                // Implements all three requirements
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results");
}

#[test]
fn test_markdown_annotation_in_heading() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Important Feature <glassware type="requirement" id="req-heading" />

            Some description text here.
        "#,
        )
        .run_glassware()
        .assert_stdout_contains("1 result")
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
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements

            The system must handle errors gracefully. <glassware type="requirement" id="req-para" />
        "#,
        )
        .run_glassware()
        .assert_stdout_contains("1 result")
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
        .with_markdown(
            "design/reqs.md",
            r#"
            * Must process data <glassware type="requirement" id="req-func" />
        "#,
        )
        .with_typescript(
            "src/processor.ts",
            r#"
            // glassware[type="implementation", id="impl-func", requirements="req-func"]
            function processData(data: string): string {
                return data.toUpperCase();
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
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
        .with_markdown(
            "design/reqs.md",
            r#"
            * Must have a Handler class <glassware type="requirement" id="req-class" />
        "#,
        )
        .with_typescript(
            "src/handler.ts",
            r#"
            // glassware[type="implementation", id="impl-class", requirements="req-class"]
            class Handler {
                handle() {
                    console.log("handling");
                }
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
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
        .with_markdown(
            "design/reqs.md",
            r#"
            * Must export config <glassware type="requirement" id="req-var" />
        "#,
        )
        .with_typescript(
            "src/config.ts",
            r#"
            // glassware[type="implementation", id="impl-var", requirements="req-var"]
            const config = {
                debug: true,
                port: 3000
            };
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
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
        .with_markdown(
            "design/reqs.md",
            r#"
            * Must handle complex logic <glassware type="requirement" id="req-region" />
        "#,
        )
        .with_typescript(
            "src/logic.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-region", requirements="req-region"]
            if (condition) {
                doSomething();
            } else {
                doSomethingElse();
            }
            console.log("done");
            // glassware-end[id="impl-region"]
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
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
        .with_markdown(
            "design/reqs.md",
            r#"
            * Requirement 1 <glassware type="requirement" id="req-1" />
            * Requirement 2 <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_typescript(
            "src/multi.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-1", requirements="req-1"]
            function first() {
                return 1;
            }
            // glassware-end[id="impl-1"]

            // glassware-begin[type="implementation", id="impl-2", requirements="req-2"]
            function second() {
                return 2;
            }
            // glassware-end[id="impl-2"]
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results");
}

#[test]
fn test_typescript_unmatched_begin() {
    TestProject::new()
        .with_typescript(
            "src/bad.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-bad", requirements="req-bad"]
            function something() {}
            // Missing glassware-end
        "#,
        )
        .run_glassware()
        .assert_failure()
        .assert_stderr_contains("Unmatched glassware-begin");
}

#[test]
fn test_typescript_unmatched_end() {
    TestProject::new()
        .with_typescript(
            "src/bad.ts",
            r#"
            function something() {}
            // glassware-end[id="nonexistent-id"]
        "#,
        )
        .run_glassware()
        .assert_failure()
        .assert_stderr_contains("no matching glassware-begin");
}

#[test]
fn test_show_command_requirement() {
    let output = TestProject::new()
        .with_markdown(
            "design/test.md",
            r#"
            # Test Requirements
            * First requirement <glassware type="requirement" id="show-req-001" />
        "#,
        )
        .run_glassware_with_args(&["show", "show-req-001"])
        .assert_success();

    // Parse JSON output
    let json: serde_json::Value =
        serde_json::from_str(&output.stdout()).expect("Output should be valid JSON");

    // Verify fields
    assert_eq!(json["id"], "show-req-001");
    assert_eq!(json["type"], "requirement");
    assert!(json["location"]["file_path"]
        .as_str()
        .unwrap()
        .contains("design/test.md"));
    assert!(json["location"]["start_line"].is_number());
    assert!(json["location"]["end_line"].is_number());
}

#[test]
fn test_show_command_implementation() {
    let output = TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            * Requirement <glassware type="requirement" id="req-x" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-x", requirements="req-x"]
            function doSomething() {
                console.log("test");
            }
        "#,
        )
        .run_glassware_with_args(&["show", "impl-x"])
        .assert_success();

    let json: serde_json::Value =
        serde_json::from_str(&output.stdout()).expect("Output should be valid JSON");

    assert_eq!(json["id"], "impl-x");
    assert_eq!(json["type"], "implementation");
    // Requirements should be in attributes, not a separate field
    assert_eq!(json["attributes"]["requirements"][0], "req-x");
    assert!(json["location"]["file_path"]
        .as_str()
        .unwrap()
        .contains("src/impl.ts"));
}

#[test]
fn test_show_command_not_found() {
    TestProject::new()
        .with_markdown(
            "design/test.md",
            r#"
            * Requirement <glassware type="requirement" id="exists" />
        "#,
        )
        .run_glassware_with_args(&["show", "does-not-exist"])
        .assert_failure()
        .assert_stderr_contains("not found");
}

#[test]
fn test_typescript_annotation_without_statement() {
    TestProject::new()
        .with_typescript(
            "src/bad.ts",
            r#"
            function validFunction() {}
            // glassware[type="implementation", id="impl-orphan", requirements="req-1"]
        "#,
        )
        .run_glassware()
        .assert_failure()
        .assert_stderr_contains("not followed by a valid statement");
}

#[test]
fn test_typescript_overlapping_regions() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            * Requirement 1 <glassware type="requirement" id="req-overlap-1" />
            * Requirement 2 <glassware type="requirement" id="req-overlap-2" />
        "#,
        )
        .with_typescript(
            "src/overlap.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-outer", requirements="req-overlap-1"]
            function outerFunction() {
                // glassware-begin[type="implementation", id="impl-inner", requirements="req-overlap-2"]
                const x = 1;
            }
            // glassware-end[id="impl-outer"]
            const y = 2;
            // glassware-end[id="impl-inner"]
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results");
}

#[test]
fn test_show_helpers() {
    TestProject::new()
        .with_markdown(
            "design/test.md",
            r#"
            * Requirement <glassware type="requirement" id="req-helper" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-helper", requirements="req-helper"]
            function doWork() {
                return 42;
            }
        "#,
        )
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
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements Table

            | Feature | Description |
            |---------|-------------|
            | Auth | User authentication <glassware type="requirement" id="req-table" /> |
        "#,
        )
        .run_glassware()
        .assert_stdout_contains("1 result")
        .assert_stdout_contains("req-table")
        .show_annotation("req-table")
        .assert_id("req-table")
        .assert_type("requirement")
        .assert_file_contains("design/reqs.md");
}

#[test]
fn test_markdown_annotation_in_blockquote() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements

            > Important: The system must be secure. <glassware type="requirement" id="req-quote" />
        "#,
        )
        .run_glassware()
        .assert_stdout_contains("1 result")
        .assert_stdout_contains("req-quote")
        .show_annotation("req-quote")
        .assert_id("req-quote")
        .assert_type("requirement")
        .assert_file_contains("design/reqs.md");
}

#[test]
fn test_markdown_annotation_in_footnote() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements

            See the security requirement[^1].

            [^1]: Must implement encryption <glassware type="requirement" id="req-footnote" />
        "#,
        )
        .run_glassware()
        .assert_stdout_contains("1 result")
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
fn test_diff_no_changes() {
    // When there are no code changes, the diff should show no changes
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/auth.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function authenticate(user: string) {
                return validateUser(user);
            }
        "#,
        )
        .commit("Initial commit")
        .diff_json("impls", "HEAD")
        .assert_query_name("impls")
        .assert_no_changes();
}

#[test]
fn test_diff_with_code_changes() {
    // When code changes overlap with query-matched nodes, they should be tracked
    // We use a multi-line region so the function body changes overlap with the annotation
    // Using impls-grouped query which has group_by = "outgoing.implements"
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/auth.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-1", requirements="req-1"]
            function authenticate(user: string) {
                return validateUser(user);
            }
            // glassware-end[id="impl-1"]
        "#,
        )
        .commit("Initial implementation")
        .with_typescript(
            "src/auth.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-1", requirements="req-1"]
            function authenticate(user: string) {
                const validated = validateUser(user);
                logAuthAttempt(user);
                return validated;
            }
            // glassware-end[id="impl-1"]
        "#,
        )
        .commit("Add logging to auth")
        .diff_json("impls-grouped", "HEAD~1")
        .assert_query_name("impls-grouped")
        .assert_group_count(1)
        .assert_has_group("req-1")
        .assert_has_change("impl-1")
        .assert_orphaned_count(0);
}

#[test]
fn test_diff_grouped_by_requirement() {
    // The impls-grouped query has group_by = "outgoing.implements", so changes should be grouped by requirement
    // Use multi-line regions so the function body changes overlap with the annotation
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-auth" />
            * Logging requirement <glassware type="requirement" id="req-log" />
        "#,
        )
        .with_typescript(
            "src/auth.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-auth", requirements="req-auth"]
            function authenticate(user: string) {
                return validateUser(user);
            }
            // glassware-end[id="impl-auth"]
        "#,
        )
        .with_typescript(
            "src/logger.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-log", requirements="req-log"]
            function log(message: string) {
                console.log(message);
            }
            // glassware-end[id="impl-log"]
        "#,
        )
        .commit("Initial implementation")
        .with_typescript(
            "src/auth.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-auth", requirements="req-auth"]
            function authenticate(user: string) {
                const result = validateUser(user);
                return result;
            }
            // glassware-end[id="impl-auth"]
        "#,
        )
        .with_typescript(
            "src/logger.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-log", requirements="req-log"]
            function log(message: string) {
                const timestamp = new Date().toISOString();
                console.log(`[${timestamp}] ${message}`);
            }
            // glassware-end[id="impl-log"]
        "#,
        )
        .commit("Update both modules")
        .diff_json("impls-grouped", "HEAD~1")
        .assert_group_count(2)
        .assert_has_group("req-auth")
        .assert_has_group("req-log")
        .assert_group_has_changes("req-auth", 1)
        .assert_group_has_changes("req-log", 1);
}

#[test]
fn test_diff_flat_without_group_by() {
    // The reqs query has no group_by, so output should be flat
    // The change to the requirement line directly overlaps with the annotation
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
# Requirements
* First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .commit("Initial commit")
        .with_markdown(
            "design/reqs.md",
            r#"
# Requirements
* First requirement UPDATED <glassware type="requirement" id="req-1" />
        "#,
        )
        .commit("Update requirement text")
        .diff_json("reqs", "HEAD~1")
        .assert_query_name("reqs")
        .assert_changes_count(1)
        .assert_has_change("req-1");
}

#[test]
fn test_diff_orphaned_changes() {
    // Changes to files without query-matched annotations should be orphaned
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/auth.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function authenticate(user: string) {
                return validateUser(user);
            }
        "#,
        )
        .with_typescript(
            "src/utils.ts",
            r#"
            // No glassware annotation here
            function helper() {
                return "helper";
            }
        "#,
        )
        .commit("Initial commit")
        .with_typescript(
            "src/utils.ts",
            r#"
            // No glassware annotation here
            function helper() {
                return "modified helper";
            }
        "#,
        )
        .commit("Change utils")
        .diff_json("impls", "HEAD~1")
        .assert_orphaned_count(1)  // The change to utils.ts is orphaned (no matching annotation)
        .assert_has_orphaned_file("utils.ts");
}

#[test]
fn test_diff_with_invalid_query() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .commit("Initial commit")
        .run_glassware_with_args(&["diff", "nonexistent-query", "--from", "HEAD"])
        .assert_failure()
        .assert_stderr_contains("not found");
}

#[test]
fn test_diff_with_invalid_commitish() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .commit("Initial commit")
        .run_glassware_with_args(&["diff", "reqs", "--from", "nonexistent-commit"])
        .assert_failure()
        .assert_stderr_contains("Invalid commitish");
}

#[test]
fn test_diff_text_output() {
    // Use multi-line region so the change overlaps with the annotation
    // Using impls-grouped query to get grouped output
    let output = TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/auth.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-1", requirements="req-1"]
            function authenticate(user: string) {
                return validateUser(user);
            }
            // glassware-end[id="impl-1"]
        "#,
        )
        .commit("Initial implementation")
        .with_typescript(
            "src/auth.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-1", requirements="req-1"]
            function authenticate(user: string) {
                const validated = validateUser(user);
                logAuthAttempt(user);
                return validated;
            }
            // glassware-end[id="impl-1"]
        "#,
        )
        .commit("Add logging to auth")
        .diff_text("impls-grouped", "HEAD~1");

    // Text output should contain the query name and diff info
    assert!(output.contains("impls-grouped"), "Output should contain query name");
    assert!(output.contains("impl-1") || output.contains("req-1"), "Output should contain node info");
}

// ============================================================================
// File Discovery and .gitignore Tests
// ============================================================================

#[test]
fn test_files_in_nested_directories() {
    // Test that we can find files in any directory structure
    TestProject::new()
        .with_markdown(
            "docs/requirements.md",
            r#"
            # Requirements
            * Requirement 1 <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_markdown(
            "specs/features/auth.md",
            r#"
            # Auth Spec
            * Auth requirement <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_typescript(
            "lib/auth.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-2"]
            function authenticate() {}
        "#,
        )
        .with_typescript(
            "packages/core/index.ts",
            r#"
            // glassware[type="implementation", id="impl-2", requirements="req-1"]
            export const version = "1.0.0";
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results");
}

#[test]
fn test_gitignore_excludes_directory() {
    // Test that .gitignore excludes entire directories
    TestProject::new()
        .with_file(".gitignore", "node_modules/\n")
        .with_markdown(
            "docs/reqs.md",
            r#"
            # Requirements
            * Requirement 1 <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/app.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function main() {}
        "#,
        )
        // Create a file in node_modules with a requirement annotation
        .with_markdown(
            "node_modules/some-package/README.md",
            r#"
            # Should be ignored
            * This should not be found <glassware type="requirement" id="req-ignored" />
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results"); // req-1 is implemented, req-ignored is not found
}

#[test]
fn test_gitignore_excludes_specific_files() {
    // Test that .gitignore can exclude specific file patterns
    TestProject::new()
        .with_file(".gitignore", "*.tmp.md\n*.draft.ts\n")
        .with_markdown(
            "docs/reqs.md",
            r#"
            # Requirements
            * Requirement 1 <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_markdown(
            "docs/draft.tmp.md",
            r#"
            # Draft (should be ignored)
            * Draft requirement <glassware type="requirement" id="req-draft" />
        "#,
        )
        .with_typescript(
            "src/app.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function main() {}
        "#,
        )
        .with_typescript(
            "src/experimental.draft.ts",
            r#"
            // glassware[type="implementation", id="impl-draft", requirements="req-draft"]
            function experimental() {}
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results"); // req-1 is implemented, req-draft is ignored
}

#[test]
fn test_nested_gitignore_files() {
    // Test that nested .gitignore files are respected
    TestProject::new()
        .with_file(".gitignore", "build/\n")
        .with_file("packages/.gitignore", "*.test.ts\n")
        .with_markdown(
            "docs/reqs.md",
            r#"
            # Requirements
            * Requirement 1 <glassware type="requirement" id="req-1" />
            * Requirement 2 <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_typescript(
            "packages/app.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function main() {}
        "#,
        )
        .with_typescript(
            "packages/app.test.ts",
            r#"
            // This should be ignored by packages/.gitignore
            // glassware[type="implementation", id="impl-test", requirements="req-2"]
            function test() {}
        "#,
        )
        .with_markdown(
            "build/docs.md",
            r#"
            # Build docs (should be ignored)
            * Build requirement <glassware type="requirement" id="req-build" />
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("1 result") // req-2 is unmet (impl-test is ignored)
        .assert_stdout_contains("req-2");
}

#[test]
fn test_respects_git_excluded_files() {
    // Test that files are found regardless of directory names
    // (as long as they're not in .gitignore)
    TestProject::new()
        .with_markdown(
            "random/deep/nested/path/spec.md",
            r#"
            # Deeply nested spec
            * Deep requirement <glassware type="requirement" id="req-deep" />
        "#,
        )
        .with_typescript(
            "another/path/code.ts",
            r#"
            // glassware[type="implementation", id="impl-deep", requirements="req-deep"]
            function deepCode() {}
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results"); // req-deep is implemented
}

// ============================================================================
// Query Command Tests
// ============================================================================

#[test]
fn test_query_unmet_text_output() {
    // Smoke test for text output format
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function impl() {}
        "#,
        )
        .query_text("unmet-requirements")
        .assert_success()
        .assert_stdout_contains("req-2")
        .assert_stdout_contains("requirement")
        .assert_stdout_contains("Location")
        .assert_stdout_contains("Text") // Text column header
        .assert_stdout_contains("Second requirement") // Annotated text content
        .assert_stdout_contains("1 result");
}

#[test]
fn test_query_unmet_empty_text_output() {
    // Smoke test for empty text output
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function impl() {}
        "#,
        )
        .query_text("unmet-requirements")
        .assert_success()
        .assert_stdout_contains("No results");
}

#[test]
fn test_query_impls_text_output() {
    // Smoke test for impls query text output
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function impl() {}
        "#,
        )
        .query_text("impls")
        .assert_success()
        .assert_stdout_contains("impl-1")
        .assert_stdout_contains("implementation")
        .assert_stdout_contains("1 result");
}

#[test]
fn test_query_unmet_json_single_result() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function impl() {}
        "#,
        )
        .query_json("unmet-requirements")
        .assert_query_name("unmet-requirements")
        .assert_count(1)
        .assert_has_node("req-2")
        .assert_not_has_node("req-1")
        .assert_node_type("req-2", "requirement")
        .assert_node_file_contains("req-2", "reqs.md");
}

#[test]
fn test_query_unmet_json_empty() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function impl() {}
        "#,
        )
        .query_json("unmet-requirements")
        .assert_query_name("unmet-requirements")
        .assert_count(0);
}

#[test]
fn test_query_impls_json() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function impl() {}
        "#,
        )
        .query_json("impls")
        .assert_query_name("impls")
        .assert_count(1)
        .assert_has_node("impl-1")
        .assert_node_type("impl-1", "implementation")
        .assert_node_file_contains("impl-1", "impl.ts");
}

#[test]
fn test_query_json_multiple_results() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
            * Third requirement <glassware type="requirement" id="req-3" />
        "#,
        )
        .query_json("unmet-requirements")
        .assert_query_name("unmet-requirements")
        .assert_count(3)
        .assert_has_node("req-1")
        .assert_has_node("req-2")
        .assert_has_node("req-3");
}

#[test]
fn test_query_json_structure() {
    // Verify the complete JSON structure
    let query_result = TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function impl() {}
        "#,
        )
        .query_json("impls");

    let json = query_result.json();

    // Verify top-level structure
    assert!(json["query"].is_string());
    assert!(json["count"].is_number());
    assert!(json["nodes"].is_array());

    // Verify node structure
    let node = &json["nodes"][0];
    assert!(node["id"].is_string());
    assert!(node["type"].is_string());
    assert!(node["file"].is_string());
    assert!(node["line"].is_number());
    assert!(node["text"].is_string()); // text field should be present
    assert!(node["attributes"].is_object());
}

#[test]
fn test_query_json_text_contains_annotated_content() {
    // Verify the text field contains the actual annotated content
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements

            * User authentication requirement <glassware type="requirement" id="req-auth" />
        "#,
        )
        .query_json("unmet-requirements")
        .assert_count(1)
        .assert_has_node("req-auth")
        .assert_node_has_text("req-auth")
        .assert_node_text_contains("req-auth", "User authentication requirement");
}

#[test]
fn test_query_json_text_multiline() {
    // Verify multiline text is captured
    TestProject::new()
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-multi", requirements="req-1"]
            function doSomething() {
                return true;
            }
            // glassware-end[id="impl-multi"]
        "#,
        )
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * Test requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .query_json("impls")
        .assert_count(1)
        .assert_has_node("impl-multi")
        .assert_node_has_text("impl-multi")
        .assert_node_text_contains("impl-multi", "function doSomething")
        .assert_node_text_contains("impl-multi", "return true");
}

#[test]
fn test_query_nonexistent_shows_available_queries() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .run_glassware_with_args(&["query", "nonexistent"])
        .assert_failure()
        .assert_stderr_contains("not found")
        .assert_stderr_contains("Available queries");
}

#[test]
fn test_query_help_shows_usage() {
    TestProject::new()
        .run_glassware_with_args(&["query", "--help"])
        .assert_success()
        .assert_stdout_contains("Execute a named query")
        .assert_stdout_contains("--format");
}

// =============================================================================
// Query Grouping Tests
// =============================================================================

#[test]
fn test_query_grouped_by_cli_flag_json() {
    // Test grouping implementations by their requirements using CLI flag
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function impl1() {}

            // glassware[type="implementation", id="impl-2", requirements="req-2"]
            function impl2() {}
        "#,
        )
        .query_grouped_json("impls", "outgoing.implements")
        .assert_query_name("impls")
        .assert_group_by("outgoing.implements")
        .assert_total_count(2)
        .assert_group_count(2)
        .assert_group_has_members("req-1", 1)
        .assert_group_has_members("req-2", 1)
        .assert_group_contains_member("req-1", "impl-1")
        .assert_group_contains_member("req-2", "impl-2");
}

#[test]
fn test_query_grouped_text_output() {
    // Test grouped text output shows group headers
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function impl1() {}
        "#,
        )
        .run_glassware_with_args(&["query", "impls", "--group-by", "outgoing.implements"])
        .assert_success()
        .assert_stdout_contains("grouped by: outgoing.implements")
        .assert_stdout_contains("## req-1")
        .assert_stdout_contains("impl-1")
        .assert_stdout_contains("1 member(s)")
        .assert_stdout_contains("1 result(s) in 1 group(s)");
}

#[test]
fn test_query_grouped_mode_duplicate() {
    // Test that duplicate mode shows node in multiple groups
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-both", requirements="req-1,req-2"]
            function implBoth() {}
        "#,
        )
        .query_grouped_json_with_mode("impls", "outgoing.implements", "duplicate")
        .assert_query_name("impls")
        .assert_group_count(2)
        // In duplicate mode, impl-both appears in both groups
        .assert_group_has_members("req-1", 1)
        .assert_group_has_members("req-2", 1)
        .assert_group_contains_member("req-1", "impl-both")
        .assert_group_contains_member("req-2", "impl-both");
}

#[test]
fn test_query_grouped_mode_unique() {
    // Test that unique mode shows node in only first matching group
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-both", requirements="req-1,req-2"]
            function implBoth() {}
        "#,
        )
        .query_grouped_json_with_mode("impls", "outgoing.implements", "unique")
        .assert_query_name("impls")
        // In unique mode, impl-both appears in only one group
        .assert_total_count(1)
        .assert_group_count(1);
}

#[test]
fn test_query_grouped_from_config() {
    // Test that group_by in config works without CLI flag
    TestProject::new()
        .with_config(
            r#"
            node_types = ["requirement", "implementation"]

            [edge_types.implements]
            attribute = "requirements"
            from = "implementation"
            to = "requirement"

            [queries.impls]
            filter = "type:implementation"
            group_by = "outgoing.implements"
        "#,
        )
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function impl1() {}
        "#,
        )
        .run_glassware_with_args(&["query", "impls", "--format", "json"])
        .assert_success()
        .assert_stdout_contains("\"group_by\"")
        .assert_stdout_contains("\"groups\"")
        .assert_stdout_contains("\"req-1\"");
}

#[test]
fn test_query_grouped_cli_overrides_config() {
    // Test that CLI --group-by overrides config group_by
    TestProject::new()
        .with_config(
            r#"
            node_types = ["requirement", "implementation"]

            [edge_types.implements]
            attribute = "requirements"
            from = "implementation"
            to = "requirement"

            [queries.impls]
            filter = "type:implementation"
            group_by = "outgoing.implements"
        "#,
        )
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function impl1() {}
        "#,
        )
        // Use a different group_by path via CLI
        .run_glassware_with_args(&["query", "impls", "--group-by", "incoming.tests", "--format", "json"])
        .assert_success()
        // Should use CLI's group_by, not config's
        .assert_stdout_contains("\"group_by\": \"incoming.tests\"");
}

#[test]
fn test_query_grouped_ungrouped_nodes() {
    // Test that nodes without matching group keys end up in ungrouped bucket
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_typescript(
            "src/impl.ts",
            r#"
            // Implementation without any requirements (orphan)
            // glassware[type="implementation", id="impl-orphan"]
            function implOrphan() {}
        "#,
        )
        .query_grouped_json("impls", "outgoing.implements")
        .assert_query_name("impls")
        .assert_total_count(1)
        .assert_group_count(1)
        .assert_has_ungrouped(1);
}

#[test]
fn test_query_grouped_help_shows_flags() {
    // Verify help shows grouping options
    TestProject::new()
        .run_glassware_with_args(&["query", "--help"])
        .assert_success()
        .assert_stdout_contains("--group-by")
        .assert_stdout_contains("--group-mode");
}

// ============================================================================
// Rust Parser Tests
// ============================================================================

#[test]
fn test_rust_annotation_on_function() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            * Must process data <glassware type="requirement" id="req-func" />
        "#,
        )
        .with_file(
            "src/processor.rs",
            r#"
            // glassware[type="implementation", id="impl-func", requirements="req-func"]
            fn process_data(data: &str) -> String {
                data.to_uppercase()
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-func")
        .assert_id("impl-func")
        .assert_type("implementation")
        .assert_has_requirement("req-func")
        .assert_file_contains("src/processor.rs");
}

#[test]
fn test_rust_annotation_on_struct() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            * Must have Config struct <glassware type="requirement" id="req-struct" />
        "#,
        )
        .with_file(
            "src/config.rs",
            r#"
            // glassware[type="implementation", id="impl-struct", requirements="req-struct"]
            struct Config {
                name: String,
                value: i32,
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-struct")
        .assert_id("impl-struct")
        .assert_type("implementation")
        .assert_has_requirement("req-struct")
        .assert_file_contains("src/config.rs");
}

#[test]
fn test_rust_annotation_on_enum() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            * Must have Status enum <glassware type="requirement" id="req-enum" />
        "#,
        )
        .with_file(
            "src/status.rs",
            r#"
            // glassware[type="implementation", id="impl-enum", requirements="req-enum"]
            enum Status {
                Active,
                Inactive,
                Pending,
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-enum")
        .assert_id("impl-enum")
        .assert_type("implementation")
        .assert_has_requirement("req-enum")
        .assert_file_contains("src/status.rs");
}

#[test]
fn test_rust_annotation_on_impl_block() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            * Must implement Config methods <glassware type="requirement" id="req-impl" />
        "#,
        )
        .with_file(
            "src/config.rs",
            r#"
            struct Config {
                name: String,
            }

            // glassware[type="implementation", id="impl-block", requirements="req-impl"]
            impl Config {
                fn new(name: String) -> Self {
                    Config { name }
                }
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-block")
        .assert_id("impl-block")
        .assert_type("implementation")
        .assert_has_requirement("req-impl")
        .assert_file_contains("src/config.rs");
}

#[test]
fn test_rust_annotation_on_method_inside_impl() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            * Must have new() constructor <glassware type="requirement" id="req-new" />
            * Must have validate() method <glassware type="requirement" id="req-validate" />
        "#,
        )
        .with_file(
            "src/config.rs",
            r#"
            struct Config {
                name: String,
            }

            impl Config {
                // glassware[type="implementation", id="impl-new", requirements="req-new"]
                fn new(name: String) -> Self {
                    Config { name }
                }

                // glassware[type="implementation", id="impl-validate", requirements="req-validate"]
                fn validate(&self) -> bool {
                    !self.name.is_empty()
                }
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-new")
        .assert_id("impl-new")
        .assert_type("implementation")
        .assert_has_requirement("req-new")
        .assert_file_contains("src/config.rs");
}

#[test]
fn test_rust_annotation_on_trait() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            * Must define Processor trait <glassware type="requirement" id="req-trait" />
        "#,
        )
        .with_file(
            "src/processor.rs",
            r#"
            // glassware[type="implementation", id="impl-trait", requirements="req-trait"]
            trait Processor {
                fn process(&self, data: &str) -> String;
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-trait")
        .assert_id("impl-trait")
        .assert_type("implementation")
        .assert_has_requirement("req-trait");
}

#[test]
fn test_rust_annotation_on_method_inside_trait() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            * Must define process method <glassware type="requirement" id="req-process" />
        "#,
        )
        .with_file(
            "src/processor.rs",
            r#"
            trait Processor {
                // glassware[type="implementation", id="impl-process", requirements="req-process"]
                fn process(&self, data: &str) -> String;
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-process")
        .assert_id("impl-process")
        .assert_type("implementation")
        .assert_has_requirement("req-process");
}

#[test]
fn test_rust_multi_line_region() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            * Must have auth module <glassware type="requirement" id="req-auth" />
        "#,
        )
        .with_file(
            "src/auth.rs",
            r#"
            // glassware-begin[type="implementation", id="impl-auth", requirements="req-auth"]
            fn authenticate(user: &str) -> bool {
                validate_user(user)
            }

            fn validate_user(user: &str) -> bool {
                !user.is_empty()
            }
            // glassware-end[id="impl-auth"]
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-auth")
        .assert_id("impl-auth")
        .assert_type("implementation")
        .assert_has_requirement("req-auth");
}

#[test]
fn test_rust_multiple_requirements() {
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            * Requirement 1 <glassware type="requirement" id="req-1" />
            * Requirement 2 <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_file(
            "src/multi.rs",
            r#"
            // glassware[type="implementation", id="impl-multi", requirements="req-1,req-2"]
            fn implements_both() {
                // This function implements multiple requirements
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-multi")
        .assert_id("impl-multi")
        .assert_has_requirement("req-1")
        .assert_has_requirement("req-2");
}

#[test]
fn test_rust_annotation_without_item() {
    TestProject::new()
        .with_file(
            "src/bad.rs",
            r#"
            fn valid_function() {}
            // glassware[type="implementation", id="impl-orphan", requirements="req-1"]
        "#,
        )
        .run_glassware()
        .assert_failure()
        .assert_stderr_contains("not followed by a valid statement");
}

#[test]
fn test_rust_unmatched_begin() {
    TestProject::new()
        .with_file(
            "src/bad.rs",
            r#"
            // glassware-begin[type="implementation", id="impl-unmatched", requirements="req-1"]
            fn some_function() {}
            // Missing glassware-end
        "#,
        )
        .run_glassware()
        .assert_failure()
        .assert_stderr_contains("Unmatched glassware-begin");
}

#[test]
fn test_rust_unmatched_end() {
    TestProject::new()
        .with_file(
            "src/bad.rs",
            r#"
            fn some_function() {}
            // glassware-end[id="nonexistent"]
        "#,
        )
        .run_glassware()
        .assert_failure()
        .assert_stderr_contains("no matching glassware-begin");
}

#[test]
fn test_rust_cross_language_tracing() {
    // Test that Rust implementations can link to markdown requirements
    TestProject::new()
        .with_markdown(
            "design/reqs.md",
            r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-auth" />
            * Config requirement <glassware type="requirement" id="req-config" />
        "#,
        )
        .with_file(
            "src/auth.rs",
            r#"
            // glassware[type="implementation", id="impl-auth", requirements="req-auth"]
            fn authenticate(user: &str) -> bool {
                !user.is_empty()
            }
        "#,
        )
        .with_typescript(
            "src/config.ts",
            r#"
            // glassware[type="implementation", id="impl-config", requirements="req-config"]
            const config = { debug: true };
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results"); // All requirements implemented
}

#[test]
fn test_annotations_inside_strings_are_not_parsed() {
    // Reproduce an issue where annotations inside string literals inside a mod block
    // were erroneously being parsed as real annotations.
    //
    // The bug: when processing items inside a `mod` block, the trailing gap check
    // scanned from cursor to source.len() instead of to the mod's end position.
    // This caused annotation patterns in strings OUTSIDE the mod to be parsed
    // as if they were inside the mod.
    //
    // Without the fix, this test fails with:
    // "Annotation at line N is not followed by a valid statement"
    TestProject::new()
        .with_file(
            "src/test_file.rs",
            r##"
mod test_harness {
    fn helper() {}
}

fn test_with_embedded_annotations() {
    // This string contains what looks like an annotation, but shouldn't be parsed
    let test_code = r#"
        // glassware[type="implementation", id="fake-impl", requirements="fake-req"]
        function notReal() {}
    "#;
    println!("{}", test_code);
}
"##,
        )
        .query_text("impls")
        .assert_success()
        .assert_stdout_contains("No results");
}
