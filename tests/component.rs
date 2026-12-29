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
    fs::write(dir.join("src/main.rs"),r#"
        use igata_guest::{ComponentValue::{Handle,Unsigned}, Instance, Limits, Trap};
        fn main(){
            let mut vm=Instance::new((),Limits::default()).unwrap();
            assert_eq!(vm.invoke_component("seen",&[]),Ok(Some(Unsigned(0))));
            let widget = vm.invoke_component("construct",&[Unsigned(601)]).unwrap().unwrap();
            assert_eq!(widget,Handle(601));
            assert_eq!(vm.invoke_component("borrow",std::slice::from_ref(&widget)),Ok(Some(Unsigned(601))));
            assert_eq!(vm.invoke_component("seen",&[]),Ok(Some(Unsigned(0))));
            assert_eq!(vm.invoke_component("consume",&[widget]),Ok(None));
            assert_eq!(vm.invoke_component("seen",&[]),Ok(Some(Unsigned(601))));
            for value in [0,1,40,u32::MAX as u64] {
                assert_eq!(vm.invoke_component("roundtrip",&[Unsigned(value)]),Ok(Some(Unsigned(value))));
                assert_eq!(vm.invoke_component("seen",&[]),Ok(Some(Unsigned(value))));
            }
            assert_eq!(vm.invoke_component("stale",&[]),Err(Trap::InvalidReference));
            assert_eq!(vm.invoke_component("seen",&[]),Ok(Some(Unsigned(9))));
            assert_eq!(vm.invoke_component("wrong",&[]),Err(Trap::InvalidReference));
            assert_eq!(vm.invoke_component("seen",&[]),Ok(Some(Unsigned(9))));
            assert_eq!(vm.invoke_component("cleanup",&[]),Ok(None));
            assert_eq!(vm.invoke_component("seen",&[]),Ok(Some(Unsigned(11))));
            assert_eq!(vm.invoke_component("roundtrip",&[Unsigned(77)]),Err(Trap::Unreachable));
            assert_eq!(vm.invoke_component("seen",&[]),Ok(Some(Unsigned(77))));
            assert_eq!(vm.invoke_component("mix",&[Handle(31),Handle(0)]),Err(Trap::InvalidArguments));
            assert_eq!(vm.invoke_component("forged",&[Unsigned(0)]),Err(Trap::InvalidReference));
            assert_eq!(vm.invoke_component("twice",&[]),Err(Trap::InvalidReference));
            assert_eq!(vm.invoke_component("cleanup",&[]),Ok(None));
            assert_eq!(vm.invoke_component("seen",&[]),Ok(Some(Unsigned(29))));
            assert_eq!(vm.invoke_component("leak",&[Handle(42)]),Err(Trap::InvalidReference));
            assert_eq!(vm.invoke_component("trap",&[Handle(42)]),Err(Trap::Unreachable));
            assert_eq!(vm.invoke_component("release",&[Handle(42)]),Ok(None));
            assert!(vm.rt.resources.unwrap().entries.is_empty());
        }"#).unwrap();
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
