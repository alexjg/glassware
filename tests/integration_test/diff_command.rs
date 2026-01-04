use crate::TestProject;

#[test]
fn test_diff_no_changes() {
    // When there are no code changes, the diff should show no changes
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_file(
            "src/auth.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function authenticate(user: string) {
                return validateUser(user);
            }
        "#,
        )
        .commit("Initial commit")
        .diff_json("impls", "HEAD")
        .assert_query_name("impls")
        .assert_no_changes();
}

#[test]
fn test_diff_with_code_changes() {
    // When code changes overlap with query-matched nodes, they should be tracked
    // We use a multi-line region so the function body changes overlap with the annotation
    // Using impls-grouped query which has group_by = "outgoing.implements"
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_file(
            "src/auth.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-1", requirements="req-1"]
            function authenticate(user: string) {
                return validateUser(user);
            }
            // glassware-end[id="impl-1"]
        "#,
        )
        .commit("Initial implementation")
        .with_file(
            "src/auth.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-1", requirements="req-1"]
            function authenticate(user: string) {
                const validated = validateUser(user);
                logAuthAttempt(user);
                return validated;
            }
            // glassware-end[id="impl-1"]
        "#,
        )
        .commit("Add logging to auth")
        .diff_json("impls-grouped", "HEAD~1")
        .assert_query_name("impls-grouped")
        .assert_group_count(1)
        .assert_has_group("req-1")
        .assert_has_change("impl-1")
        .assert_orphaned_count(0);
}

#[test]
fn test_diff_grouped_by_requirement() {
    // The impls-grouped query has group_by = "outgoing.implements", so changes should be grouped by requirement
    // Use multi-line regions so the function body changes overlap with the annotation
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-auth" />
            * Logging requirement <glassware type="requirement" id="req-log" />
        "#,
        )
        .with_file(
            "src/auth.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-auth", requirements="req-auth"]
            function authenticate(user: string) {
                return validateUser(user);
            }
            // glassware-end[id="impl-auth"]
        "#,
        )
        .with_file(
            "src/logger.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-log", requirements="req-log"]
            function log(message: string) {
                console.log(message);
            }
            // glassware-end[id="impl-log"]
        "#,
        )
        .commit("Initial implementation")
        .with_file(
            "src/auth.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-auth", requirements="req-auth"]
            function authenticate(user: string) {
                const result = validateUser(user);
                return result;
            }
            // glassware-end[id="impl-auth"]
        "#,
        )
        .with_file(
            "src/logger.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-log", requirements="req-log"]
            function log(message: string) {
                const timestamp = new Date().toISOString();
                console.log(`[${timestamp}] ${message}`);
            }
            // glassware-end[id="impl-log"]
        "#,
        )
        .commit("Update both modules")
        .diff_json("impls-grouped", "HEAD~1")
        .assert_group_count(2)
        .assert_has_group("req-auth")
        .assert_has_group("req-log")
        .assert_group_has_changes("req-auth", 1)
        .assert_group_has_changes("req-log", 1);
}

#[test]
fn test_diff_flat_without_group_by() {
    // The reqs query has no group_by, so output should be flat
    // The change to the requirement line directly overlaps with the annotation
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
# Requirements
* First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .commit("Initial commit")
        .with_file(
            "design/reqs.md",
            r#"
# Requirements
* First requirement UPDATED <glassware type="requirement" id="req-1" />
        "#,
        )
        .commit("Update requirement text")
        .diff_json("reqs", "HEAD~1")
        .assert_query_name("reqs")
        .assert_changes_count(1)
        .assert_has_change("req-1");
}

#[test]
fn test_diff_orphaned_changes() {
    // Changes to files without query-matched annotations should be orphaned
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_file(
            "src/auth.ts",
            r#"
            // glassware[type="implementation", id="impl-1", requirements="req-1"]
            function authenticate(user: string) {
                return validateUser(user);
            }
        "#,
        )
        .with_file(
            "src/utils.ts",
            r#"
            // No glassware annotation here
            function helper() {
                return "helper";
            }
        "#,
        )
        .commit("Initial commit")
        .with_file(
            "src/utils.ts",
            r#"
            // No glassware annotation here
            function helper() {
                return "modified helper";
            }
        "#,
        )
        .commit("Change utils")
        .diff_json("impls", "HEAD~1")
        .assert_orphaned_count(1)  // The change to utils.ts is orphaned (no matching annotation)
        .assert_has_orphaned_file("utils.ts");
}

#[test]
fn test_diff_with_invalid_query() {
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .commit("Initial commit")
        .run_glassware_with_args(&["diff", "nonexistent-query", "--from", "HEAD"])
        .assert_failure()
        .assert_stderr_contains("not found");
}

#[test]
fn test_diff_with_invalid_commitish() {
    TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * First requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .commit("Initial commit")
        .run_glassware_with_args(&["diff", "reqs", "--from", "nonexistent-commit"])
        .assert_failure()
        .assert_stderr_contains("Invalid commitish");
}

#[test]
fn test_diff_text_output() {
    // Use multi-line region so the change overlaps with the annotation
    // Using impls-grouped query to get grouped output
    let output = TestProject::new()
        .with_file(
            "design/reqs.md",
            r#"
            # Requirements
            * Auth requirement <glassware type="requirement" id="req-1" />
        "#,
        )
        .with_file(
            "src/auth.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-1", requirements="req-1"]
            function authenticate(user: string) {
                return validateUser(user);
            }
            // glassware-end[id="impl-1"]
        "#,
        )
        .commit("Initial implementation")
        .with_file(
            "src/auth.ts",
            r#"
            // glassware-begin[type="implementation", id="impl-1", requirements="req-1"]
            function authenticate(user: string) {
                const validated = validateUser(user);
                logAuthAttempt(user);
                return validated;
            }
            // glassware-end[id="impl-1"]
        "#,
        )
        .commit("Add logging to auth")
        .diff_text("impls-grouped", "HEAD~1");

    // Text output should contain the query name and diff info
    assert!(output.contains("impls-grouped"), "Output should contain query name");
    assert!(output.contains("impl-1") || output.contains("req-1"), "Output should contain node info");
}

