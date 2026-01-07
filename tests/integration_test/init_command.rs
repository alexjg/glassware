use super::TestProject;

const EXPECTED_DEFAULT_CONFIG: &'static str = r#"
node_types = [
    "requirement",
    "implementation",
]

[edge_types.implements]
attribute = "requirements"
from = "implementation"
to = "requirement"

[queries.unmet-requirements]
filter = "type:requirement AND NOT exists(incoming.implements)"

[queries.impls]
filter = "type:implementation"
"#;

// glassware[type="test", id="init-creates-toml--1fe20c19", tests="requirement-init-default-config--8d2bbd7e"]
#[test]
fn init_creates_glassware_toml() {
    let project = TestProject::new_empty();
    project.run_glassware_with_args(&["init"]).assert_success();

    let content = project.read_file("glassware.toml");

    let expected_toml = toml::from_str::<toml::Value>(&EXPECTED_DEFAULT_CONFIG)
        .expect("Expected content should be valid TOML");
    let actual_toml =
        toml::from_str::<toml::Value>(&content).expect("glassware.toml should be valid TOML");

    assert_eq!(
        expected_toml, actual_toml,
        "glassware.toml content does not match expected"
    );
}

// glassware[id="cli-init-throws-if-existing-config--8d306273", type="test", tests="requirement-cli-init-existing--5e8055e5"]
#[test]
fn init_throws_if_existing_config() {
    let project = TestProject::new();
    project.run_glassware_with_args(&["init"]).assert_failure();
}

#[test]
fn init_with_force_overwrites_existing_config() {
    let project = TestProject::new().with_file(
        "glassware.toml",
        r#"
            node_types = ["requirement"]
        "#,
    );
    project
        .run_glassware_with_args(&["init", "--force"])
        .assert_success();

    let content = project.read_file("glassware.toml");

    let expected_toml = toml::from_str::<toml::Value>(&EXPECTED_DEFAULT_CONFIG)
        .expect("Expected content should be valid TOML");
    let actual_toml =
        toml::from_str::<toml::Value>(&content).expect("glassware.toml should be valid TOML");

    assert_eq!(
        expected_toml, actual_toml,
        "glassware.toml content does not match expected"
    );
}
