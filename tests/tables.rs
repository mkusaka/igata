use std::{fs, path::Path, process::Command};

#[test]
fn generated_tables_preserve_state_across_indirect_calls_and_restores() {
    let dir = std::env::temp_dir().join(format!("igata-tables-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    igata::generate(
        Path::new("tests/guests/tables.wat"),
        &dir,
        &igata::Options {
            split_crates: 3,
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(dir.join("src/main.rs"), include_str!("fixtures/tables.in")).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--quiet", "--offline", "-j1", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_PROFILE_DEV_PANIC", "abort")
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}
