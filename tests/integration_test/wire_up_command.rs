use crate::TestProject;

#[test]
fn test_wire_up_help_shows_usage() {
    TestProject::new()
        .with_file(
            "design/test.md",
            r#"* Test <glassware type="requirement" id="req00001" />"#,
        )
        .run_glassware_with_args(&["wire-up-annotations", "--help"])
        .assert_success()
        .assert_stdout_contains("dry-run")
        .assert_stdout_contains("format");
}

#[test]
fn test_wire_up_no_wip_annotations() {
    // When there are no WIP annotations, nothing to wire up
    TestProject::new()
        .with_file(
            "design/test.md",
            r#"* Test <glassware type="requirement" id="req00001" />"#,
        )
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_success()
        .assert_update_count(0);
}

#[test]
fn test_wire_up_dry_run_shows_changes() {
    // When there are WIP annotations, dry run shows what would change
    TestProject::new()
        .with_file(
            "design/test.md",
            r#"* Test <glassware type="requirement" id="userlogin--wip" />"#,
        )
        .run_glassware_with_args(&["wire-up-annotations", "--dry-run", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_dry_run()
        .assert_update_count(1)
        .assert_has_update("userlogin--wip");
}

#[test]
fn test_wire_up_wip_annotation_generates_id() {
    // A WIP annotation should get a new generated ID
    let project = TestProject::new()
        .with_file(
            "design/test.md",
            r#"* Test <glassware type="requirement" id="userauth--wip" />"#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_success()
        .assert_update_count(1)
        .assert_annotations_wired(1)
        .assert_references_resolved(0)
        .assert_has_update("userauth--wip");

    // Get the new value and verify it's a valid generated ID
    let new_value = result.get_new_value("userauth--wip").expect("should have new value");
    assert!(
        new_value.starts_with("userauth--"),
        "New value should start with 'userauth--', got: {}",
        new_value
    );
    let hex_id = &new_value[10..]; // Skip "userauth--"
    assert_eq!(hex_id.len(), 8, "Generated ID should be 8 characters");
    assert!(
        hex_id.chars().all(|c| c.is_ascii_hexdigit()),
        "Generated ID should be hex, got: {}",
        hex_id
    );

    // Verify the file was updated
    let content = result.read_file("design/test.md");
    assert!(content.contains(&new_value), "File should contain new value");
    assert!(!content.contains("--wip"), "File should not contain --wip");

    // Verify the annotation can be found with `show` command
    result.show_annotation(hex_id).assert_type("requirement");
}

#[test]
fn test_wire_up_wip_reference_resolved() {
    // A WIP reference should resolve to an existing annotation
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"* Auth requirement <glassware type="requirement" id="userauth--abc12345" />"#,
        )
        .with_file(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="implauth1", requirements="requirement-userauth--wip"]
            function authenticate() {}
        "#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_success()
        .assert_update_count(1)
        .assert_annotations_wired(0)
        .assert_references_resolved(1)
        .assert_has_update("requirement-userauth--wip");

    // Verify the reference was resolved correctly
    let new_value = result
        .get_new_value("requirement-userauth--wip")
        .expect("should have new value");
    assert_eq!(
        new_value, "requirement-userauth--abc12345",
        "Reference should resolve to the existing annotation"
    );

    // Verify the file was updated
    let content = result.read_file("src/impl.ts");
    assert!(
        content.contains("requirement-userauth--abc12345"),
        "File should contain resolved reference"
    );
    assert!(!content.contains("--wip"), "File should not contain --wip");
}

#[test]
fn test_wire_up_error_no_match() {
    // A WIP reference with no matching annotation should show error in JSON
    TestProject::new()
        .with_file(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="implxxxx", requirements="requirement-nonexistent--wip"]
            function doSomething() {}
        "#,
        )
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_failure()
        .wire_up_json()
        .assert_error()
        .assert_error_count(1)
        .assert_has_error_type("no_match");
}

#[test]
fn test_wire_up_error_ambiguous_match() {
    // A WIP reference matching multiple annotations should show error in JSON
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            * Login 1 <glassware type="requirement" id="login--abc12345" />
            * Login 2 <glassware type="requirement" id="login--def67890" />
        "#,
        )
        .with_file(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impllog1", requirements="requirement-login--wip"]
            function login() {}
        "#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_failure()
        .wire_up_json()
        .assert_error()
        .assert_error_count(1)
        .assert_has_error_type("ambiguous");

    // Verify error contains candidates
    let errors = result.json()["errors"].as_array().unwrap();
    let candidates = errors[0]["candidates"].as_array().expect("should have candidates");
    assert_eq!(candidates.len(), 2, "Should have 2 candidates");
}

#[test]
fn test_wire_up_multiple_wip_annotations() {
    // Multiple WIP annotations should each get unique IDs
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            * First <glassware type="requirement" id="firstreq--wip" />
            * Second <glassware type="requirement" id="secondrq--wip" />
        "#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_success()
        .assert_update_count(2)
        .assert_annotations_wired(2)
        .assert_files_modified(1)
        .assert_has_update("firstreq--wip")
        .assert_has_update("secondrq--wip");

    // Get the new values and verify they're different
    let first_new = result.get_new_value("firstreq--wip").expect("should have first");
    let second_new = result.get_new_value("secondrq--wip").expect("should have second");
    assert_ne!(first_new, second_new, "Generated IDs should be unique");

    // Verify the file was updated with both new IDs
    let content = result.read_file("design/reqs.md");
    assert!(content.contains(&first_new), "File should contain first new ID");
    assert!(content.contains(&second_new), "File should contain second new ID");
    assert!(!content.contains("--wip"), "File should not contain --wip");
}

#[test]
fn test_wire_up_case_insensitive_matching() {
    // WIP reference matching should be case-insensitive
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"* Auth <glassware type="requirement" id="UserAuth--abc12345" />"#,
        )
        .with_file(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="implauth", requirements="requirement-userauth--wip"]
            function authenticate() {}
        "#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_success()
        .assert_update_count(1)
        .assert_references_resolved(1);

    // Verify case-insensitive match resolved correctly
    let new_value = result
        .get_new_value("requirement-userauth--wip")
        .expect("should have new value");
    assert!(
        new_value.contains("abc12345"),
        "Should resolve to the existing annotation with abc12345"
    );
}

#[test]
fn test_wire_up_actually_modifies_files() {
    // When not in dry-run mode, files should be modified
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"* Test <glassware type="requirement" id="testreq--wip" />"#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_success()
        .assert_update_count(1);

    // Get the new value from JSON
    let new_value = result.get_new_value("testreq--wip").expect("should have new value");

    // Verify the file actually contains the new value
    let content = result.read_file("design/reqs.md");
    assert!(
        content.contains(&new_value),
        "File should contain new value '{}', got: {}",
        new_value,
        content
    );
    assert!(
        !content.contains("--wip"),
        "File should not contain --wip after wire-up"
    );
}

#[test]
fn test_wire_up_file_content_updated() {
    // Verify the file content is actually changed using JSON to extract the new value
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"* Test <glassware type="requirement" id="myreq--wip" />"#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_success()
        .assert_update_count(1)
        .assert_annotations_wired(1);

    // Get the new value from JSON
    let new_value = result.get_new_value("myreq--wip").expect("should have new value");
    assert!(
        new_value.starts_with("myreq--"),
        "New value should preserve prefix"
    );

    // Extract the hex ID
    let hex_id = &new_value[7..]; // Skip "myreq--"
    assert_eq!(hex_id.len(), 8, "Generated ID should be 8 characters");
    assert!(
        hex_id.chars().all(|c| c.is_ascii_hexdigit()),
        "Generated ID should be hex, got: {}",
        hex_id
    );

    // Verify file content
    let content = result.read_file("design/reqs.md");
    assert!(content.contains(&new_value), "File should contain new value");
    assert!(!content.contains("--wip"), "File should not contain --wip");

    // Verify the annotation can be found with `show` command
    result.show_annotation(hex_id).assert_type("requirement");
}

#[test]
fn test_wire_up_reference_resolved_in_file() {
    // Verify that WIP references in implementation files are resolved
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"* Auth <glassware type="requirement" id="auth--abc12345" />"#,
        )
        .with_file(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="implauth", requirements="requirement-auth--wip"]
            function authenticate() {}
        "#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_success()
        .assert_update_count(1)
        .assert_references_resolved(1);

    // Verify the reference was resolved correctly
    let new_value = result
        .get_new_value("requirement-auth--wip")
        .expect("should have new value");
    assert_eq!(
        new_value, "requirement-auth--abc12345",
        "Reference should resolve to existing annotation"
    );

    // Read the implementation file and verify content
    let content = result.read_file("src/impl.ts");
    assert!(
        !content.contains("--wip"),
        "File should not contain --wip after wire-up"
    );
    assert!(
        content.contains("requirement-auth--abc12345"),
        "Reference should be resolved in file"
    );

    // Verify the implementation annotation via show command
    result
        .show_annotation("implauth")
        .assert_type("implementation")
        .assert_has_requirement("auth--abc12345");
}

#[test]
fn test_wire_up_no_changes_on_error() {
    // When there's an error (no match), files should not be modified
    let project = TestProject::new()
        .with_file(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="implxxxx", requirements="requirement-nonexistent--wip"]
            function doSomething() {}
        "#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_failure()
        .wire_up_json()
        .assert_error();

    // Read the file - should still contain wip
    let content = result.read_file("src/impl.ts");
    assert!(
        content.contains("--wip"),
        "File should still contain --wip after failed wire-up"
    );
}

#[test]
fn test_wire_up_multiple_files_updated() {
    // Multiple files with WIP annotations should all be updated
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"* First <glassware type="requirement" id="first--wip" />"#,
        )
        .with_file(
            "design/more.md",
            r#"* Second <glassware type="requirement" id="second--wip" />"#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_success()
        .assert_update_count(2)
        .assert_files_modified(2)
        .assert_has_update_for_file("reqs.md")
        .assert_has_update_for_file("more.md");

    // Get the new values
    let first_new = result.get_new_value("first--wip").expect("should have first");
    let second_new = result.get_new_value("second--wip").expect("should have second");

    // Both files should be updated with their respective new values
    let content1 = result.read_file("design/reqs.md");
    let content2 = result.read_file("design/more.md");

    assert!(content1.contains(&first_new), "reqs.md should contain first new ID");
    assert!(content2.contains(&second_new), "more.md should contain second new ID");
    assert!(!content1.contains("--wip"), "reqs.md should not contain --wip");
    assert!(!content2.contains("--wip"), "more.md should not contain --wip");
}

#[test]
fn test_wire_up_prefix_only_reference_resolved() {
    // A prefix-only reference (no --wip suffix) should resolve to existing annotation
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"* Auth <glassware type="requirement" id="userauth--abc12345" />"#,
        )
        .with_file(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="implauth--wip", requirements="requirement-userauth"]
            function authenticate() {}
        "#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_success()
        .assert_references_resolved(1)
        // The prefix-only reference is normalized to canonical WIP form internally
        .assert_has_update("requirement-userauth--wip");

    // Verify resolved to the full ID
    let new_value = result
        .get_new_value("requirement-userauth--wip")
        .expect("should have new value");
    assert_eq!(
        new_value, "requirement-userauth--abc12345",
        "Prefix-only reference should resolve to existing annotation"
    );

    // Verify the file was updated
    let content = result.read_file("src/impl.ts");
    assert!(
        content.contains("requirement-userauth--abc12345"),
        "File should contain resolved reference"
    );
    assert!(
        !content.contains("requirements=\"requirement-userauth\""),
        "File should not contain prefix-only reference after wire-up"
    );
}

#[test]
fn test_wire_up_prefix_only_no_description_fails() {
    // A prefix-only reference without a description should fail
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"* Auth <glassware type="requirement" id="userauth--abc12345" />"#,
        )
        .with_file(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="implauth--wip", requirements="requirement"]
            function authenticate() {}
        "#,
        )
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_failure();
}

// ============================================================================
// Interactive disambiguation tests (using rexpect for TTY simulation)
// ============================================================================

#[test]
fn test_wire_up_interactive_select_first() {
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
* Login via email <glassware type="requirement" id="login--abc12345" />
* Login via social <glassware type="requirement" id="login--def67890" />
"#,
        )
        .with_file(
            "src/impl.ts",
            r#"
// glassware[type="implementation", id="impl-login--wip", requirements="requirement-login--wip"]
function doLogin() {}
"#,
        );

    let mut session = project.spawn_interactive(&["wire-up-annotations", "--interactive"]);

    // Wait for the prompt and capture output to see which candidate is option 1
    let (output, _) = session
        .exp_regex(r"Enter number to select")
        .expect("Should show disambiguation prompt");

    // Determine which candidate is option 1 based on the output
    let first_is_abc = output.contains("1. requirement-login--abc12345");

    // Select the first option
    session.send_line("1").expect("Failed to send selection");

    // Expect success message
    session
        .exp_string("Applied")
        .expect("Should show success message");

    session.exp_eof().expect("Process should exit");

    // Verify the file was updated with whichever candidate was option 1
    let content = project.read_file("src/impl.ts");
    let expected_id = if first_is_abc { "abc12345" } else { "def67890" };
    assert!(
        content.contains(&format!("requirement-login--{}", expected_id)),
        "Should resolve to option 1 ({}), got: {}",
        expected_id,
        content
    );
    assert!(
        !content.contains("requirements=\"requirement-login--wip\""),
        "Should not contain --wip after wire-up"
    );
}

#[test]
fn test_wire_up_interactive_select_second() {
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
* Login via email <glassware type="requirement" id="login--abc12345" />
* Login via social <glassware type="requirement" id="login--def67890" />
"#,
        )
        .with_file(
            "src/impl.ts",
            r#"
// glassware[type="implementation", id="impl-login--wip", requirements="requirement-login--wip"]
function doLogin() {}
"#,
        );

    let mut session = project.spawn_interactive(&["wire-up-annotations", "--interactive"]);

    // Wait for the prompt and capture output to see which candidate is option 2
    let (output, _) = session
        .exp_regex(r"Enter number to select")
        .expect("Should show disambiguation prompt");

    // Determine which candidate is option 2
    let second_is_abc = output.contains("2. requirement-login--abc12345");

    // Select the second option
    session.send_line("2").expect("Failed to send selection");

    // Expect success message
    session
        .exp_string("Applied")
        .expect("Should show success message");

    session.exp_eof().expect("Process should exit");

    // Verify the file was updated with whichever candidate was option 2
    let content = project.read_file("src/impl.ts");
    let expected_id = if second_is_abc { "abc12345" } else { "def67890" };
    assert!(
        content.contains(&format!("requirement-login--{}", expected_id)),
        "Should resolve to option 2 ({}), got: {}",
        expected_id,
        content
    );
}

#[test]
fn test_wire_up_interactive_quit() {
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
* Login via email <glassware type="requirement" id="login--abc12345" />
* Login via social <glassware type="requirement" id="login--def67890" />
"#,
        )
        .with_file(
            "src/impl.ts",
            r#"
// glassware[type="implementation", id="impl-login--wip", requirements="requirement-login--wip"]
function doLogin() {}
"#,
        );

    let mut session = project.spawn_interactive(&["wire-up-annotations", "--interactive"]);

    // Wait for the prompt
    session
        .exp_regex(r"Enter number to select")
        .expect("Should show disambiguation prompt");

    // Quit
    session.send_line("q").expect("Failed to send quit");

    // Process should exit
    session.exp_eof().expect("Process should exit");

    // Verify the file was NOT updated (still contains --wip)
    let content = project.read_file("src/impl.ts");
    assert!(
        content.contains("--wip"),
        "Should still contain --wip after quitting, got: {}",
        content
    );
}

#[test]
fn test_wire_up_wip_rewrites_glassware_end_annotations() {
    // WIP annotations should be rewired even if they are in glassware-end blocks
    let project = TestProject::new()
        .with_file(
            "src/main.rs",
            r#"
            // glassware-begin[type="implementation", id="reqwip--wip"]
            // fn do_something() {}
            // glassware-end[id="reqwip--wip"]
        "#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_success()
        .assert_update_count(2)  // 2 updates: one for glassware-begin, one for glassware-end
        .assert_annotations_wired(1)
        .assert_has_update("reqwip--wip");

    // Get the new value and verify it's a valid generated ID
    let new_value = result.get_new_value("reqwip--wip").expect("should have new value");
    assert!(
        new_value.starts_with("reqwip--"),
        "New value should start with 'reqwip--', got: {}",
        new_value
    );

    // Verify the file was updated
    let content = result.read_file("src/main.rs");
    assert!(content.contains(&new_value), "File should contain new value");
    assert!(!content.contains("--wip"), "File should not contain --wip");

    // The last line of the file should still be the glassware-end line, but with updated ID
    let lines: Vec<&str> = content.lines().collect();
    let last_line = lines.last().expect("File should have lines");
    assert!(
        last_line.contains(&format!("glassware-end[id=\"{}\"]", new_value)),
        "Last line should be updated glassware-end, got: {}",
        last_line
    );
}

#[test]
fn test_wire_up_wip_rewrites_glassware_end_annotations_typescript() {
    // WIP annotations should be rewired even if they are in glassware-end blocks (TypeScript)
    let project = TestProject::new()
        .with_file(
            "src/main.ts",
            r#"
            // glassware-begin[type="implementation", id="reqwip--wip"]
            function doSomething() {}
            // glassware-end[id="reqwip--wip"]
        "#,
        );
    let result = project
        .run_glassware_with_args(&["wire-up-annotations", "--format=json"])
        .assert_success()
        .wire_up_json()
        .assert_success()
        .assert_update_count(2)  // 2 updates: one for glassware-begin, one for glassware-end
        .assert_annotations_wired(1)
        .assert_has_update("reqwip--wip");

    // Get the new value and verify it's a valid generated ID
    let new_value = result.get_new_value("reqwip--wip").expect("should have new value");
    assert!(
        new_value.starts_with("reqwip--"),
        "New value should start with 'reqwip--', got: {}",
        new_value
    );

    // Verify the file was updated
    let content = result.read_file("src/main.ts");
    assert!(content.contains(&new_value), "File should contain new value");
    assert!(!content.contains("--wip"), "File should not contain --wip");

    // The last line of the file should still be the glassware-end line, but with updated ID
    let lines: Vec<&str> = content.lines().collect();
    let last_line = lines.last().expect("File should have lines");
    assert!(
        last_line.contains(&format!("glassware-end[id=\"{}\"]", new_value)),
        "Last line should be updated glassware-end, got: {}",
        last_line
    );
}
