use std::process::Command;
use tempfile::TempDir;

/// Helper to create a test project with git initialized
fn create_test_project() -> TempDir {
    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    let temp_path = temp_dir.path();

    Command::new("git")
        .args(["init"])
        .current_dir(temp_path)
        .output()
        .expect("Failed to init git repo");

    std::fs::create_dir(temp_path.join("design")).expect("Failed to create design dir");
    std::fs::create_dir(temp_path.join("src")).expect("Failed to create src dir");

    temp_dir
}

#[test]
fn test_list_requirements_from_markdown() {
    let temp_dir = create_test_project();
    let temp_path = temp_dir.path();

    let md_content = r#"# Test Requirements

* First requirement <glassware type="requirement" id="test-req-001" />
* Second requirement <glassware type="requirement" id="test-req-002" />
"#;
    std::fs::write(temp_path.join("design/test.md"), md_content)
        .expect("Failed to write markdown file");

    let binary_path = env!("CARGO_BIN_EXE_glassware");
    let output = Command::new(binary_path)
        .current_dir(temp_path)
        .output()
        .expect("Failed to run glassware");

    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        stdout.contains("2 total"),
        "Expected '2 total' requirements, got: {}",
        stdout
    );
    assert!(
        stdout.contains("test-req-001"),
        "Expected to find test-req-001 in output: {}",
        stdout
    );
    assert!(
        stdout.contains("test-req-002"),
        "Expected to find test-req-002 in output: {}",
        stdout
    );
}

#[test]
fn test_no_requirements_found() {
    let temp_dir = create_test_project();
    let temp_path = temp_dir.path();

    std::fs::write(temp_path.join("design/empty.md"), "# No requirements here\n")
        .expect("Failed to write markdown file");

    let binary_path = env!("CARGO_BIN_EXE_glassware");
    let output = Command::new(binary_path)
        .current_dir(temp_path)
        .output()
        .expect("Failed to run glassware");

    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        stdout.contains("0 total"),
        "Expected '0 total' requirements, got: {}",
        stdout
    );
}

#[test]
fn test_error_when_not_in_git_repo() {
    let temp_dir = TempDir::new().expect("Failed to create temp dir");
    let temp_path = temp_dir.path();

    let binary_path = env!("CARGO_BIN_EXE_glassware");
    let output = Command::new(binary_path)
        .current_dir(temp_path)
        .output()
        .expect("Failed to run glassware");

    assert!(
        !output.status.success(),
        "Expected command to fail when not in git repo"
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(".git"),
        "Expected error message about .git, got: {}",
        stderr
    );
}

#[test]
fn test_implementation_links_to_requirement() {
    let temp_dir = create_test_project();
    let temp_path = temp_dir.path();

    // Create a requirement
    let md_content = r#"# Requirements
* Must parse files <glassware type="requirement" id="req-parse" />
"#;
    std::fs::write(temp_path.join("design/reqs.md"), md_content)
        .expect("Failed to write markdown file");

    // Create an implementation that references the requirement
    let ts_content = r#"
// glassware[type=implementation, id=impl-parse, requirements=req-parse]
function parseFiles() {
    return [];
}
"#;
    std::fs::write(temp_path.join("src/parser.ts"), ts_content)
        .expect("Failed to write typescript file");

    let binary_path = env!("CARGO_BIN_EXE_glassware");
    let output = Command::new(binary_path)
        .current_dir(temp_path)
        .output()
        .expect("Failed to run glassware");

    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        stdout.contains("1 total"),
        "Expected 1 total requirement, got: {}",
        stdout
    );
    assert!(
        stdout.contains("1 implemented"),
        "Expected 1 implemented, got: {}",
        stdout
    );
    assert!(
        stdout.contains("0 unimplemented"),
        "Expected 0 unimplemented, got: {}",
        stdout
    );
    assert!(
        stdout.contains("All requirements are implemented"),
        "Expected success message, got: {}",
        stdout
    );
    assert!(
        output.status.success(),
        "Expected exit code 0 when all requirements implemented"
    );
}

#[test]
fn test_unimplemented_requirements_exit_code_1() {
    let temp_dir = create_test_project();
    let temp_path = temp_dir.path();

    // Create requirements but no implementations
    let md_content = r#"# Requirements
* First <glassware type="requirement" id="req-1" />
* Second <glassware type="requirement" id="req-2" />
"#;
    std::fs::write(temp_path.join("design/reqs.md"), md_content)
        .expect("Failed to write markdown file");

    let binary_path = env!("CARGO_BIN_EXE_glassware");
    let output = Command::new(binary_path)
        .current_dir(temp_path)
        .output()
        .expect("Failed to run glassware");

    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        stdout.contains("2 unimplemented"),
        "Expected 2 unimplemented, got: {}",
        stdout
    );
    assert!(
        !output.status.success(),
        "Expected exit code 1 when requirements are unimplemented"
    );
}

#[test]
fn test_partial_implementation() {
    let temp_dir = create_test_project();
    let temp_path = temp_dir.path();

    // Create two requirements
    let md_content = r#"# Requirements
* Req A <glassware type="requirement" id="req-a" />
* Req B <glassware type="requirement" id="req-b" />
"#;
    std::fs::write(temp_path.join("design/reqs.md"), md_content)
        .expect("Failed to write markdown file");

    // Only implement one
    let ts_content = r#"
// glassware[type=implementation, id=impl-a, requirements=req-a]
function implA() {}
"#;
    std::fs::write(temp_path.join("src/impl.ts"), ts_content)
        .expect("Failed to write typescript file");

    let binary_path = env!("CARGO_BIN_EXE_glassware");
    let output = Command::new(binary_path)
        .current_dir(temp_path)
        .output()
        .expect("Failed to run glassware");

    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        stdout.contains("2 total"),
        "Expected 2 total, got: {}",
        stdout
    );
    assert!(
        stdout.contains("1 implemented"),
        "Expected 1 implemented, got: {}",
        stdout
    );
    assert!(
        stdout.contains("1 unimplemented"),
        "Expected 1 unimplemented, got: {}",
        stdout
    );
    assert!(
        stdout.contains("req-b"),
        "Expected req-b to be listed as unimplemented, got: {}",
        stdout
    );
}

#[test]
fn test_error_on_missing_requirement_reference() {
    let temp_dir = create_test_project();
    let temp_path = temp_dir.path();

    // Create an implementation that references a non-existent requirement
    let ts_content = r#"
// glassware[type=implementation, id=impl-orphan, requirements=non-existent-req]
function orphan() {}
"#;
    std::fs::write(temp_path.join("src/orphan.ts"), ts_content)
        .expect("Failed to write typescript file");

    let binary_path = env!("CARGO_BIN_EXE_glassware");
    let output = Command::new(binary_path)
        .current_dir(temp_path)
        .output()
        .expect("Failed to run glassware");

    assert!(
        !output.status.success(),
        "Expected failure when referencing non-existent requirement"
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("non-existent-req"),
        "Expected error to mention missing requirement, got: {}",
        stderr
    );
}
