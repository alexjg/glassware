use crate::TestProject;

#[test]
fn test_query_grouped_by_cli_flag_json() {
    // Test grouping implementations by their requirements using CLI flag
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
            function impl1() {}

            // glassware[type="implementation", id="impl-2", requirements="req-2"]
            function impl2() {}
        "#,
        )
        .query_grouped_json("impls", "outgoing.implements")
        .assert_query_name("impls")
        .assert_group_by("outgoing.implements")
        .assert_total_count(2)
        .assert_group_count(2)
        .assert_group_has_members("req-1", 1)
        .assert_group_has_members("req-2", 1)
        .assert_group_contains_member("req-1", "impl-1")
        .assert_group_contains_member("req-2", "impl-2");
}

#[test]
fn test_query_grouped_text_output() {
    // Test grouped text output shows group headers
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
            function impl1() {}
        "#,
        )
        .run_glassware_with_args(&["query", "impls", "--group-by", "outgoing.implements"])
        .assert_success()
        .assert_stdout_contains("grouped by: outgoing.implements")
        .assert_stdout_contains("## req-1")
        .assert_stdout_contains("impl-1")
        .assert_stdout_contains("1 member(s)")
        .assert_stdout_contains("1 result(s) in 1 group(s)");
}

#[test]
fn test_query_grouped_mode_duplicate() {
    // Test that duplicate mode shows node in multiple groups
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
            // glassware[type="implementation", id="impl-both", requirements="req-1,req-2"]
            function implBoth() {}
        "#,
        )
        .query_grouped_json_with_mode("impls", "outgoing.implements", "duplicate")
        .assert_query_name("impls")
        .assert_group_count(2)
        // In duplicate mode, impl-both appears in both groups
        .assert_group_has_members("req-1", 1)
        .assert_group_has_members("req-2", 1)
        .assert_group_contains_member("req-1", "impl-both")
        .assert_group_contains_member("req-2", "impl-both");
}

#[test]
fn test_query_grouped_mode_unique() {
    // Test that unique mode shows node in only first matching group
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
            // glassware[type="implementation", id="impl-both", requirements="req-1,req-2"]
            function implBoth() {}
        "#,
        )
        .query_grouped_json_with_mode("impls", "outgoing.implements", "unique")
        .assert_query_name("impls")
        // In unique mode, impl-both appears in only one group
        .assert_total_count(1)
        .assert_group_count(1);
}

#[test]
fn test_query_grouped_from_config() {
    // Test that group_by in config works without CLI flag
    TestProject::new()
        .with_config(
            r#"
            node_types = ["requirement", "implementation"]

            [edge_types.implements]
            attribute = "requirements"
            from = "implementation"
            to = "requirement"

            [queries.impls]
            filter = "type:implementation"
            group_by = "outgoing.implements"
        "#,
        )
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
            function impl1() {}
        "#,
        )
        .run_glassware_with_args(&["query", "impls", "--format", "json"])
        .assert_success()
        .assert_stdout_contains("\"group_by\"")
        .assert_stdout_contains("\"groups\"")
        .assert_stdout_contains("\"req-1\"");
}

#[test]
fn test_query_grouped_cli_overrides_config() {
    // Test that CLI --group-by overrides config group_by
    TestProject::new()
        .with_config(
            r#"
            node_types = ["requirement", "implementation"]

            [edge_types.implements]
            attribute = "requirements"
            from = "implementation"
            to = "requirement"

            [queries.impls]
            filter = "type:implementation"
            group_by = "outgoing.implements"
        "#,
        )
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
            function impl1() {}
        "#,
        )
        // Use a different group_by path via CLI
        .run_glassware_with_args(&["query", "impls", "--group-by", "incoming.tests", "--format", "json"])
        .assert_success()
        // Should use CLI's group_by, not config's
        .assert_stdout_contains("\"group_by\": \"incoming.tests\"");
}

#[test]
fn test_query_grouped_ungrouped_nodes() {
    // Test that nodes without matching group keys end up in ungrouped bucket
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
            // Implementation without any requirements (orphan)
            // glassware[type="implementation", id="impl-orphan"]
            function implOrphan() {}
        "#,
        )
        .query_grouped_json("impls", "outgoing.implements")
        .assert_query_name("impls")
        .assert_total_count(1)
        .assert_group_count(1)
        .assert_has_ungrouped(1);
}

#[test]
fn test_query_grouped_help_shows_flags() {
    // Verify help shows grouping options
    TestProject::new()
        .run_glassware_with_args(&["query", "--help"])
        .assert_success()
        .assert_stdout_contains("--group-by")
        .assert_stdout_contains("--group-mode");
}


