use crate::TestProject;

#[test]
fn test_markdown_annotation_in_heading() {
    TestProject::new()
        .with_file(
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
fn test_markdown_annotation_in_section() {
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements

            ## User Management
            <glassware type="requirement" id="req-section" />

            The system must support user accounts.
        "#,
        )
        .run_glassware()
        .assert_stdout_contains("1 result")
        .assert_stdout_contains("req-section")
        .show_annotation("req-section")
        .assert_id("req-section")
        .assert_type("requirement")
        .assert_file_contains("design/reqs.md")
        .assert_lines(3, 6); // Section heading line only
}

#[test]
fn test_markdown_annotation_in_paragraph() {
    TestProject::new()
        .with_file(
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
fn test_list_requirements_from_markdown() {
    // With no implementations, all requirements are unmet
    TestProject::new()
        .with_file(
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
        .with_file("design/empty.md", "# No requirements here")
        .run_glassware()
        .assert_stdout_contains("No results");
}


#[test]
fn test_markdown_annotation_in_table() {
    TestProject::new()
        .with_file(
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
        .with_file(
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
        .with_file(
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

#[test]
fn test_annotations_in_code_blocks_are_ignored() {
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements

            ```markdown
            This is a code block and should not be parsed.
            <glassware type="requirement" id="req-codeblock" />
            ```
        "#,
        )
        .query_json("unmet-requirements")
        .assert_count(0);
}
