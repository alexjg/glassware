use crate::TestProject;

#[test]
fn test_files_in_nested_directories() {
    // Test that we can find files in any directory structure
    TestProject::new()
        .with_file(
            "docs/requirements.md",
            r#"
            # Requirements
            * Requirement 1 <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_file(
            "specs/features/auth.md",
            r#"
            # Auth Spec
            * Auth requirement <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_file(
            "lib/auth.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-2"]
            function authenticate() {}
        "#,
        )
        .with_file(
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
        .with_file(
            "docs/reqs.md",
            r#"
            # Requirements
            * Requirement 1 <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_file(
            "src/app.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function main() {}
        "#,
        )
        // Create a file in node_modules with a requirement annotation
        .with_file(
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
        .with_file(
            "docs/reqs.md",
            r#"
            # Requirements
            * Requirement 1 <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_file(
            "docs/draft.tmp.md",
            r#"
            # Draft (should be ignored)
            * Draft requirement <glassware type="requirement" id="req-draft" />
        "#,
        )
        .with_file(
            "src/app.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function main() {}
        "#,
        )
        .with_file(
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
        .with_file(
            "docs/reqs.md",
            r#"
            # Requirements
            * Requirement 1 <glassware type="requirement" id="req-1" />
            * Requirement 2 <glassware type="requirement" id="req-2" />
        "#,
        )
        .with_file(
            "packages/app.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function main() {}
        "#,
        )
        .with_file(
            "packages/app.test.ts",
            r#"
            // This should be ignored by packages/.gitignore
            // glassware[type="implementation", id="impl-test", requirements="req-2"]
            function test() {}
        "#,
        )
        .with_file(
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
        .with_file(
            "random/deep/nested/path/spec.md",
            r#"
            # Deeply nested spec
            * Deep requirement <glassware type="requirement" id="req-deep" />
        "#,
        )
        .with_file(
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

