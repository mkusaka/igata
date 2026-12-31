use std::{fs, process::Command};

#[test]
fn generated_isolation_combination() {
    let out = std::env::temp_dir().join(format!("igata-isolation-{}", std::process::id()));
    struct Temp(std::path::PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fs::create_dir(&out).unwrap();
    let _guard = Temp(out.clone());
    igata::compile(std::path::Path::new("tests/guests/isolation.wat"), &out).unwrap();
    fs::create_dir(out.join("tests")).unwrap();
    fs::write(
        out.join("tests/isolation.rs"),
        include_str!("fixtures/isolation.in"),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["test", "--quiet", "--offline", "-j1", "--manifest-path"])
            .arg(out.join("Cargo.toml"))
            .args(["--test", "isolation"])
            .env("CARGO_TARGET_DIR", out.join("target"))
            .env("CARGO_INCREMENTAL", "0")
            .env("CARGO_PROFILE_DEV_DEBUG", "0")
            .status()
            .unwrap()
            .success()
    );
}
