use std::fs;

#[test]
fn rejects_incompatible_invoke_forwarding_before_emitting_a_guest() {
    const IMPORT: &str = r#"(import "env" "invoke_iii" (func (param i32 i32 i32) (result i32)))"#;
    const TABLE: &str = "(table 1 funcref)";
    const TARGET: &str = "(func (param i32 i32) (result i32) local.get 0)";
    const TABLE_ERROR: &str = "invoke forwarding needs a private 32-bit funcref table zero";

    let root = std::env::temp_dir().join(format!("igata-invoke-validation-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let cases = [
        (
            "wrong-module",
            r#"(import "other" "invoke_iii" (func (param i32 i32 i32) (result i32)))"#,
            TABLE,
            TARGET,
            "missing env.invoke_iii function import",
        ),
        (
            "missing-target",
            IMPORT,
            TABLE,
            "(func (param i32 i32) (result f64) f64.const 0)",
            "no matching invoke target signature",
        ),
        (
            "wide-index",
            r#"(import "env" "invoke_iii" (func (param i64 i32 i32) (result i32)))"#,
            TABLE,
            TARGET,
            "invoke wrapper requires an i32 table index",
        ),
        (
            "wide-argument",
            r#"(import "env" "invoke_iii" (func (param i32 i64 i32) (result i32)))"#,
            TABLE,
            TARGET,
            "unsupported invoke wrapper scalar",
        ),
        (
            "wide-result",
            r#"(import "env" "invoke_iii" (func (param i32 i32 i32) (result i64)))"#,
            TABLE,
            TARGET,
            "unsupported invoke wrapper scalar",
        ),
        (
            "wrong-result",
            r#"(import "env" "invoke_iii" (func (param i32 i32 i32) (result f64)))"#,
            TABLE,
            TARGET,
            "incompatible invoke wrapper signature for env.invoke_iii",
        ),
        (
            "multiple-results",
            r#"(import "env" "invoke_iii" (func (param i32 i32 i32) (result i32 i32)))"#,
            TABLE,
            TARGET,
            "invoke wrapper requires at most one result",
        ),
        ("missing-table", IMPORT, "", TARGET, TABLE_ERROR),
        (
            "reference-table",
            IMPORT,
            "(table 1 externref)",
            TARGET,
            TABLE_ERROR,
        ),
        (
            "wide-table",
            IMPORT,
            "(table i64 1 funcref)",
            TARGET,
            TABLE_ERROR,
        ),
        (
            "shared-table",
            IMPORT,
            "(table shared 1 1 (ref null (shared func)))",
            TARGET,
            TABLE_ERROR,
        ),
    ];
    for (name, import, table, target, expected) in cases {
        let input = root.join(format!("{name}.wat"));
        let output = root.join(name);
        fs::write(&input, format!("(module {import} {table} {target})")).unwrap();
        let error = igata::generate(
            &input,
            &output,
            &igata::Options {
                forward_invoke: vec!["invoke_iii".into()],
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(error.contains(expected), "{name}: {error}");
        assert!(!output.exists(), "{name} left a partial guest");
    }
    fs::remove_dir_all(root).unwrap();
}
