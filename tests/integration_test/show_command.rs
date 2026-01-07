use crate::TestProject;

#[test]
fn test_show_command_requirement() {
    let project = TestProject::new()
        .with_file(
            "design/test.md",
            r#"
            # Test Requirements
            * First requirement <glassware type="requirement" id="show-req-001" />
        "#,
        );
    let output = project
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
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            * Requirement <glassware type="requirement" id="req-x" />
        "#,
        )
        .with_file(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-x", requirements="req-x"]
            function doSomething() {
                console.log("test");
            }
        "#,
        );
    let output = project
        .run_glassware_with_args(&["show", "impl-x"])
        .assert_success();

    let json: serde_json::Value =
        serde_json::from_str(&output.stdout()).expect("Output should be valid JSON");

    assert_eq!(json["id"], "impl-x");
    assert_eq!(json["type"], "implementation");
    // Requirements should be in attributes, not a separate field
    // NodeReference format is "requirement--<id>"
    assert_eq!(json["attributes"]["requirements"][0], "requirement--req-x");
    assert!(json["location"]["file_path"]
        .as_str()
        .unwrap()
        .contains("src/impl.ts"));
}

#[test]
fn test_show_command_not_found() {
    TestProject::new()
        .with_file(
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
fn test_show_helpers() {
    TestProject::new()
        .with_file(
            "design/test.md",
            r#"
            * Requirement <glassware type="requirement" id="req-helper" />
        "#,
        )
        .with_file(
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

