use super::*;

pub struct TestProject {
    temp_dir: TempDir,
    path: PathBuf,
}

impl TestProject {
    pub fn new_empty() -> Self {
        let temp_dir = TempDir::new().expect("Failed to create temp dir");
        let path = temp_dir.path().to_path_buf();

        Self { temp_dir, path }
    }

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
pub fn dedent(s: &str) -> String {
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
    pub fn run_glassware(&self) -> TestOutput<'_> {
        self.run_glassware_with_args(&["query", "unmet-requirements"])
    }

    /// Run glassware with custom arguments
    pub fn run_glassware_with_args(&self, args: &[&str]) -> TestOutput<'_> {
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
    pub fn show_annotation(&self, id: &str) -> AnnotationJson {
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
    pub fn diff_json(&self, query_name: &str, from: &str) -> DiffJson<'_> {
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
    pub fn query_text(&self, name: &str) -> TestOutput<'_> {
        self.run_glassware_with_args(&["query", name])
    }

    /// Run `glassware query <name> --format=json` and parse the JSON output
    pub fn query_json(&self, name: &str) -> QueryJson<'_> {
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
    pub fn query_grouped_json(&self, name: &str, group_by: &str) -> GroupedQueryJson<'_> {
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
    pub fn query_grouped_json_with_mode(&self, name: &str, group_by: &str, group_mode: &str) -> GroupedQueryJson<'_> {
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

    /// Spawn glassware with a pseudo-TTY for interactive testing.
    /// Returns the rexpect session for sending input and expecting output.
    pub fn spawn_interactive(&self, args: &[&str]) -> rexpect::session::PtySession {
        let binary_path = env!("CARGO_BIN_EXE_glassware");
        let mut cmd = Command::new(binary_path);
        cmd.args(args);
        cmd.current_dir(&self.path);

        rexpect::session::spawn_command(cmd, Some(30000))
            .expect("Failed to spawn glassware with PTY")
    }

    /// Read the contents of a file from the test project
    pub fn read_file(&self, path: &str) -> String {
        let file_path = self.path.join(path);
        std::fs::read_to_string(&file_path)
            .expect(&format!("Failed to read file {}", path))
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
pub struct AnnotationJson<'a> {
    _output: TestOutput<'a>,
    json: serde_json::Value,
}

impl<'a> AnnotationJson<'a> {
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

        // NodeReference format varies by whether description is present:
        // - With description: requirement-{description}--{id} e.g., requirement-auth--abc12345
        // - Without description: requirement--{id} e.g., requirement--req-helper
        // If req_id contains "--", it has description, use single dash; otherwise use double dash
        let expected_ref = if req_id.contains("--") {
            format!("requirement-{}", req_id)
        } else {
            format!("requirement--{}", req_id)
        };
        assert!(
            requirements
                .iter()
                .any(|r| r.as_str() == Some(req_id) || r.as_str() == Some(&expected_ref)),
            "Expected requirements to contain '{}' or '{}', got {:?}",
            req_id,
            expected_ref,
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
pub struct DiffJson<'a> {
    _output: TestOutput<'a>,
    json: serde_json::Value,
}

impl<'a> DiffJson<'a> {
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
pub struct QueryJson<'a> {
    _output: TestOutput<'a>,
    json: serde_json::Value,
}

impl<'a> QueryJson<'a> {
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
pub struct GroupedQueryJson<'a> {
    _output: TestOutput<'a>,
    json: serde_json::Value,
}

impl<'a> GroupedQueryJson<'a> {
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

pub struct TestOutput<'a> {
    // Keep project alive so temp dir isn't deleted
    _project: &'a TestProject,
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

impl<'a> TestOutput<'a> {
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

    /// Read the contents of a file from the test project
    pub fn read_file(&self, path: &str) -> String {
        self._project.read_file(path)
    }

    /// Run `glassware show <id>` and parse the JSON output
    /// This allows chaining after other assertions
    pub fn show_annotation(&self, id: &str) -> AnnotationJson<'_> {
        self._project.show_annotation(id)
    }

    /// Parse wire-up JSON output
    pub fn wire_up_json(self) -> WireUpJson<'a> {
        let json: serde_json::Value = serde_json::from_str(&self.stdout).expect(&format!(
            "Failed to parse wire-up JSON output.\nStdout: {}\nStderr: {}",
            self.stdout, self.stderr
        ));
        WireUpJson {
            json,
            output: self,
        }
    }
}

// ============================================================================
// WireUpJson - Helper for asserting on wire-up JSON output
// ============================================================================

pub struct WireUpJson<'a> {
    json: serde_json::Value,
    output: TestOutput<'a>,
}

impl<'a> WireUpJson<'a> {
    /// Assert status is "success"
    pub fn assert_success(self) -> Self {
        let status = self.json["status"].as_str().expect("status should be a string");
        assert_eq!(status, "success", "Expected status 'success', got '{}'", status);
        self
    }

    /// Assert status is "dry_run"
    pub fn assert_dry_run(self) -> Self {
        let status = self.json["status"].as_str().expect("status should be a string");
        assert_eq!(status, "dry_run", "Expected status 'dry_run', got '{}'", status);
        self
    }

    /// Assert status is "error"
    pub fn assert_error(self) -> Self {
        let status = self.json["status"].as_str().expect("status should be a string");
        assert_eq!(status, "error", "Expected status 'error', got '{}'", status);
        self
    }

    /// Assert total update count
    pub fn assert_update_count(self, expected: usize) -> Self {
        let count = self.json["summary"]["total_updates"]
            .as_u64()
            .expect("total_updates should be a number") as usize;
        assert_eq!(count, expected, "Expected {} updates, got {}", expected, count);
        self
    }

    /// Assert number of files modified
    pub fn assert_files_modified(self, expected: usize) -> Self {
        let count = self.json["summary"]["files_modified"]
            .as_u64()
            .expect("files_modified should be a number") as usize;
        assert_eq!(count, expected, "Expected {} files modified, got {}", expected, count);
        self
    }

    /// Assert number of annotation IDs wired up
    pub fn assert_annotations_wired(self, expected: usize) -> Self {
        let count = self.json["summary"]["annotations_wired"]
            .as_u64()
            .expect("annotations_wired should be a number") as usize;
        assert_eq!(count, expected, "Expected {} annotations wired, got {}", expected, count);
        self
    }

    /// Assert number of references resolved
    pub fn assert_references_resolved(self, expected: usize) -> Self {
        let count = self.json["summary"]["references_resolved"]
            .as_u64()
            .expect("references_resolved should be a number") as usize;
        assert_eq!(count, expected, "Expected {} references resolved, got {}", expected, count);
        self
    }

    /// Assert an update exists with the given old_value
    pub fn assert_has_update(self, old_value: &str) -> Self {
        let updates = self.json["updates"].as_array().expect("updates should be an array");
        let found = updates.iter().any(|u| u["old_value"].as_str() == Some(old_value));
        assert!(
            found,
            "Expected to find update with old_value '{}', but none found.\nUpdates: {:?}",
            old_value, updates
        );
        self
    }

    /// Assert an update exists for the given file path (substring match)
    pub fn assert_has_update_for_file(self, file_pattern: &str) -> Self {
        let updates = self.json["updates"].as_array().expect("updates should be an array");
        let found = updates.iter().any(|u| {
            u["file_path"]
                .as_str()
                .map(|p| p.contains(file_pattern))
                .unwrap_or(false)
        });
        assert!(
            found,
            "Expected to find update for file containing '{}', but none found.\nUpdates: {:?}",
            file_pattern, updates
        );
        self
    }

    /// Assert error count
    pub fn assert_error_count(self, expected: usize) -> Self {
        let count = self.json["errors"].as_array().expect("errors should be an array").len();
        assert_eq!(count, expected, "Expected {} errors, got {}", expected, count);
        self
    }

    /// Assert an error exists with the given error type
    pub fn assert_has_error_type(self, error_type: &str) -> Self {
        let errors = self.json["errors"].as_array().expect("errors should be an array");
        let found = errors.iter().any(|e| e["error_type"].as_str() == Some(error_type));
        assert!(
            found,
            "Expected to find error of type '{}', but none found.\nErrors: {:?}",
            error_type, errors
        );
        self
    }

    /// Get the new_value for an update with the given old_value
    pub fn get_new_value(&self, old_value: &str) -> Option<String> {
        let updates = self.json["updates"].as_array()?;
        updates
            .iter()
            .find(|u| u["old_value"].as_str() == Some(old_value))
            .and_then(|u| u["new_value"].as_str())
            .map(|s| s.to_string())
    }

    /// Get all updates as a vector for custom assertions
    pub fn updates(&self) -> Vec<&serde_json::Value> {
        self.json["updates"]
            .as_array()
            .map(|a| a.iter().collect())
            .unwrap_or_default()
    }

    /// Get the raw JSON for custom assertions
    pub fn json(&self) -> &serde_json::Value {
        &self.json
    }

    /// Access the underlying TestOutput for file operations
    pub fn output(&self) -> &TestOutput {
        &self.output
    }

    /// Read a file from the test project
    pub fn read_file(&self, path: &str) -> String {
        self.output.read_file(path)
    }

    /// Run show_annotation on the test project.
    /// Note: This consumes self because show_annotation takes ownership.
    pub fn show_annotation(&self, id: &str) -> AnnotationJson<'a> {
        self.output._project.show_annotation(id)
    }
}
