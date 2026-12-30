use std::{fs, path::Path, process::Command};

#[test]
fn generated_tables_preserve_state_across_indirect_calls_and_restores() {
    run_fixture("tables", include_str!("fixtures/tables.in"));
}

#[test]
fn host_sizes_nullable_imported_tables_before_active_elements() {
    run_fixture(
        "imported-tables",
        include_str!("fixtures/imported-tables.in"),
    );
}

fn run_fixture(name: &str, source: &str) {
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
    fs::write(dir.join("src/main.rs"), source).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--quiet", "--offline", "-j1", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(dir.join("target"))
            .env("CARGO_PROFILE_DEV_PANIC", "abort")
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}
