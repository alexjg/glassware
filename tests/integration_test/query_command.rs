use crate::TestProject;

// glassware[id="cli-test-query-unmet-text-output--f863a688", type="test", tests="requirement-cli-query-text-ungrouped-output--2f79ec26"]
#[test]
fn test_query_unmet_text_output() {
    // Smoke test for text output format
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_file(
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
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_file(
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
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_file(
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

// glassware[id="cli-test-query-unmet-json-single-result--7e2aabf2", type="test", tests="requirement-cli-query-result-set--9e377049,requirement-cli-query-json-output--65295bd3,requirement-cli-query-no-group-by--78f51e57,requirement-cli-query-json-ungrouped-output--999c9478"]
#[test]
fn test_query_unmet_json_single_result() {
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
            * Second requirement <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_file(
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
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_file(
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
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_file(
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
        .with_file(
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

// glassware[id="cli-test-query-json-structure--65589935", type="test", tests="requirement-cli-query-json-output--65295bd3"]
#[test]
fn test_query_json_structure() {
    // Verify the complete JSON structure
    let project = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_file(
            "src/impl.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function impl() {}
        "#,
        );
    let query_result = project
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
        .with_file(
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
        .with_file(
            "src/impl.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-multi", requirements="req-1"]
            function doSomething() {
                return true;
            }
            // glassware-end[id="impl-multi"]
        "#,
        )
        .with_file(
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

// glassware[id="cli-test-query-nonexistent-shows-available-queries--b570aad7", type="test", tests="requirement-cli-query-unknown-query--cc996a45"]
#[test]
fn test_query_nonexistent_shows_available_queries() {
    TestProject::new()
        .with_file(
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

// glassware[id="cli-test-query-invalid-format--81b4bf55", type="test", tests="requirement-cli-query-invalid-format--4b73cbb4"]
#[test]
fn test_query_invalid_format() {
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .run_glassware_with_args(&["query", "unmet-requirements", "--format", "invalid"])
        .assert_failure()
        .assert_stderr_contains("invalid");
}

#[test]
fn test_query_help_shows_usage() {
    TestProject::new()
        .run_glassware_with_args(&["query", "--help"])
        .assert_success()
        .assert_stdout_contains("Execute a named query")
        .assert_stdout_contains("--format");
}

