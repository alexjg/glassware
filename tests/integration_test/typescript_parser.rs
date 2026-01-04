use crate::TestProject;

#[test]
fn test_typescript_annotation_without_statement() {
    TestProject::new()
        .with_file(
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
        .with_file(
            "design/reqs.md",
            r#"
            * Requirement 1 <glassware type="requirement" id="req-overlap-1" />
            * Requirement 2 <glassware type="requirement" id="req-overlap-2" />
        "#,
        )
        .with_file(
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
fn test_typescript_annotation_on_function() {
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            * Must process data <glassware type="requirement" id="req-func" />
        "#,
        )
        .with_file(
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
        .with_file(
            "design/reqs.md",
            r#"
            * Must have a Handler class <glassware type="requirement" id="req-class" />
        "#,
        )
        .with_file(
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
        .with_file(
            "design/reqs.md",
            r#"
            * Must export config <glassware type="requirement" id="req-var" />
        "#,
        )
        .with_file(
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
        .with_file(
            "design/reqs.md",
            r#"
            * Must handle complex logic <glassware type="requirement" id="req-region" />
        "#,
        )
        .with_file(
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
        .with_file(
            "design/reqs.md",
            r#"
            * Requirement 1 <glassware type="requirement" id="req-1" />
            * Requirement 2 <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_file(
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
        .with_file(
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
        .with_file(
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
fn test_tolerant_graph_with_missing_requirement_reference() {
    // With tolerant graph building, missing references are collected as issues
    // rather than causing a failure. The query still runs successfully.
    // A future `glassware check` command could report these issues.
    TestProject::new()
        .with_file(
            "src/orphan.ts",
            r#"
            // glassware[type="implementation", id="impl-orphan", requirements="non-existent-req"]
            function orphan() {}
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results");
}

#[test]
fn test_typescript_invalid_reference_value() {
    // Edge attribute values must be valid AnnotationIds.
    // IDs with spaces or special characters should cause an error.
    TestProject::new()
        .with_file(
            "src/bad.ts",
            r#"
            // glassware[type="implementation", id="impl-bad", requirements="invalid id!"]
            function badRef() {}
        "#,
        )
        .run_glassware()
        .assert_failure()
        .assert_stderr_contains("Invalid reference");
}

#[test]
fn test_multiple_requirements_comma_separated() {
    // All requirements implemented, so query unmet returns no results
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * Requirement A <glassware type="requirement" id="req-a" />
            * Requirement B <glassware type="requirement" id="req-b" />
            * Requirement C <glassware type="requirement" id="req-c" />
        "#,
        )
        .with_file(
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

