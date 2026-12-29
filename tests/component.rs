#![cfg(feature = "components")]
#[test]
fn validate_and_select_nested_core() {
    let dir = std::env::temp_dir().join(format!("igata-component-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let src = dir.join("component.wat");
    std::fs::write(
        &src,
        r#"(component
        (core module (func (export "first")))
        (component (core module (func (export "second") (result i32) i32.const 2))))"#,
    )
    .unwrap();
    let output = dir.join("selected");
    let select = |index| {
        igata::generate(
            &src,
            &output,
            &igata::Options {
                extract_core: Some(index),
                ..Default::default()
            },
        )
    };
    assert!(select(2).is_err());
    select(1).unwrap();
    let code = std::fs::read_to_string(output.join("src/lib.rs")).unwrap();
    assert!(code.contains("export_second") && !code.contains("export_first"));
    std::fs::remove_dir_all(dir).unwrap();
}
