use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use tempfile::TempDir;

mod markdown_parser;
mod rust_parser;
mod typescript_parser;
mod test_harness;
mod query_grouping;
mod diff_command;
mod query_command;
mod show_command;
mod gitignore;
mod wire_up_command;

use test_harness::TestProject;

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
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * Must parse files <glassware type="requirement" id="req-parse" />
        "#,
        )
        .with_file(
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
        .with_file(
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
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * Req A <glassware type="requirement" id="req-a" />
            * Req B <glassware type="requirement" id="req-b" />
        "#,
        )
        .with_file(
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

