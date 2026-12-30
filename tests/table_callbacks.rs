use std::{fs, path::Path, process::Command};

#[test]
fn generated_callback_slots_are_typed_metered_and_checkpointed() {
    let dir = std::env::temp_dir().join(format!("igata-table-callbacks-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    igata::generate(
        Path::new("tests/guests/table_callbacks.wat"),
        &dir,
        &igata::Options {
            forward_invoke: vec!["invoke_i".into(), "invoke_ii".into()],
            split_crates: 3,
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(
        dir.join("src/main.rs"),
        include_str!("fixtures/table_callbacks.in"),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--quiet", "--offline", "-j1", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(dir.join("target"))
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}
