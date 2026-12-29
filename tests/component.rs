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

#[test]
fn linked_instances_and_canonical_values() {
    use std::{fs, path::Path, process::Command};
    let dir = std::env::temp_dir().join(format!("igata-lifts-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    igata::generate(
        Path::new("tests/guests/component.wat"),
        &dir,
        &igata::Options {
            split_crates: 3,
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(
        dir.join("src/main.rs"),
        include_str!("fixtures/component.in"),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn component_cli_lifts_string() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_igata"))
        .args(["component", "tests/guests/component.wat", "utf16", "aπ𐐀"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, "aπ𐐀\n".as_bytes());
}

#[cfg(feature = "wit")]
#[test]
fn decode_wit_signatures() {
    let file = std::path::Path::new("tests/guests/component.wat");
    let world = igata::component::wit(file).unwrap();
    assert!(
        world.contains("import double: func(value: u32) -> u32;"),
        "{world}"
    );
    assert!(
        world.contains("export utf8: func(text: string) -> string;"),
        "{world}"
    );
    assert!(world.contains("list<u8>"));
    let async_world =
        igata::component::wit(std::path::Path::new("tests/guests/async.wat")).unwrap();
    for text in [
        "import compute: async func",
        "export fetch-text: async func",
        "list<u32, 5>",
        "stream<u32>",
        "future<u32>",
        "map<u32, u32>",
    ] {
        assert!(async_world.contains(text), "{async_world}");
    }
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_igata"))
        .arg("wit")
        .arg(file)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, world.as_bytes());
    assert!(igata::component::wit(std::path::Path::new("tests/guests/control.wat")).is_err());
}

#[test]
fn guest_resources_and_reentrant_destructor() {
    use std::{fs, path::Path, process::Command};
    let dir = std::env::temp_dir().join(format!("igata-resources-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    igata::compile(Path::new("tests/guests/resource.wat"), &dir).unwrap();
    fs::write(
        dir.join("src/main.rs"),
        include_str!("fixtures/resource.in"),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_components_share_bindings_and_isolate_state() {
    run_fixture("nested", include_str!("fixtures/nested.in"));
}

#[test]
fn async_component_tasks_and_channels() {
    run_fixture("async", include_str!("fixtures/async.in"));
}

fn run_fixture(name: &str, driver: &str) {
    use std::{fs, path::Path, process::Command};
    let dir = std::env::temp_dir().join(format!("igata-{name}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    igata::generate(
        Path::new(&format!("tests/guests/{name}.wat")),
        &dir,
        &igata::Options {
            split_crates: 3,
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(dir.join("src/main.rs"), driver).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reject_component_expansion_before_emitting_rust() {
    use std::{fs, process::Command};
    let dir = std::env::temp_dir().join(format!("igata-graph-limit-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("graph.wat");
    let output = dir.join("guest");
    for (depth, copies) in [(26, 1), (12, 2)] {
        let mut body = String::new();
        for _ in 0..depth {
            body = format!(
                "(component {body}){}",
                "(instance (instantiate 0))".repeat(copies)
            );
        }
        fs::write(&input, format!("(component {body})")).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_igata"))
            .arg("compile")
            .arg(&input)
            .arg("-o")
            .arg(&output)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success() && stderr.contains("component graph exceeds limits"),
            "{stderr}"
        );
        assert!(!output.join("src/lib.rs").exists());
    }
    fs::remove_dir_all(dir).unwrap();
}
