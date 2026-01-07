use crate::TestProject;

#[test]
fn test_rust_annotation_on_function() {
    TestProject::new()
        .with_file(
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
fn test_rust_annotation_after_doc_comment() {
    // Test that annotations between doc comments and items are recognized.
    // This is a common pattern where users place the glassware annotation
    // after the doc comment but before the function signature.
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            * Must process input <glassware type="requirement" id="req-process" />
        "#,
        )
        .with_file(
            "src/processor.rs",
            r#"
            /// Processes the input data and returns the result.
            /// This is a very important function.
            // glassware[type="implementation", id="impl-process", requirements="req-process"]
            pub fn process_input(data: &str) -> String {
                data.to_uppercase()
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-process")
        .assert_id("impl-process")
        .assert_type("implementation")
        .assert_has_requirement("req-process")
        .assert_file_contains("src/processor.rs")
        .assert_lines(1, 6); // Should span from doc comment (line 1) to function end (line 6)
}

#[test]
fn test_rust_annotation_after_doc_comment_in_impl() {
    // Test that annotations between doc comments and methods inside impl blocks are recognized.
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            * Must create new instance <glassware type="requirement" id="req-new" />
        "#,
        )
        .with_file(
            "src/config.rs",
            r#"
            struct Config {
                value: i32,
            }

            impl Config {
                /// Creates a new Config with the given value.
                // glassware[type="implementation", id="impl-new", requirements="req-new"]
                pub fn new(value: i32) -> Self {
                    Config { value }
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
        .assert_lines(6, 10); // From doc comment to method end
}

#[test]
fn test_rust_annotation_after_doc_comment_in_trait() {
    // Test that annotations between doc comments and methods inside trait blocks are recognized.
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            * Must define process method <glassware type="requirement" id="req-process" />
        "#,
        )
        .with_file(
            "src/processor.rs",
            r#"
            trait Processor {
                /// Processes the input data.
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
        .assert_has_requirement("req-process")
        .assert_lines(2, 4); // From doc comment to method signature
}

#[test]
fn test_rust_annotation_after_doc_comment_in_extern() {
    // Test that annotations between doc comments and items inside extern blocks are recognized.
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            * Must declare external function <glassware type="requirement" id="req-extern" />
        "#,
        )
        .with_file(
            "src/ffi.rs",
            r#"
            extern "C" {
                /// External function from C library.
                // glassware[type="implementation", id="impl-extern", requirements="req-extern"]
                fn external_function(x: i32) -> i32;
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-extern")
        .assert_id("impl-extern")
        .assert_type("implementation")
        .assert_has_requirement("req-extern")
        .assert_lines(2, 4); // From doc comment to function declaration
}

#[test]
fn test_rust_annotation_on_struct() {
    TestProject::new()
        .with_file(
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
        .with_file(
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
        .with_file(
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
        .with_file(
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
        .with_file(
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
        .with_file(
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
        .with_file(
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
fn test_rust_region_inside_function_body() {
    // Test that glassware-begin/end regions inside function bodies are recognized,
    // and that annotations inside string literals are ignored.
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            * Must validate input <glassware type="requirement" id="req-validate" />
        "#,
        )
        .with_file(
            "src/validator.rs",
            r##"
            fn validate(input: &str) -> Result<(), String> {
                // glassware-begin[type="implementation", id="impl-validate", requirements="req-validate"]
                if input.is_empty() {
                    return Err("Input cannot be empty".to_string());
                }

                // This string contains a fake annotation that should be ignored
                let _example = r#"
                    // glassware-begin[type="implementation", id="fake-impl"]
                    This is just example text
                    // glassware-end[id="fake-impl"]
                "#;

                Ok(())
                // glassware-end[id="impl-validate"]
            }
        "##,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-validate")
        .assert_id("impl-validate")
        .assert_type("implementation")
        .assert_has_requirement("req-validate")
        .assert_lines(2, 15); // From glassware-begin to glassware-end
}

#[test]
fn test_rust_multiple_requirements() {
    TestProject::new()
        .with_file(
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
        .with_file(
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
        .with_file(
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

#[test]
fn test_rust_annotation_in_nested_function() {
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            * Must have helper <glassware type="requirement" id="req-helper" />
        "#,
        )
        .with_file(
            "src/outer.rs",
            r#"
            fn outer() {
                /// Helper function inside outer.
                // glassware[type="implementation", id="impl-helper", requirements="req-helper"]
                fn helper() -> i32 {
                    42
                }
                helper();
            }
        "#,
        )
        .run_glassware()
        .assert_success()
        .assert_stdout_contains("No results")
        .show_annotation("impl-helper")
        .assert_id("impl-helper");
}
