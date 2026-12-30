use std::{fs, path::Path, process::Command};

#[test]
fn invoke_iii_requires_opt_in_and_uses_the_live_metered_table() {
    let root = std::env::temp_dir().join(format!("igata-invoke-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    for (mode, options) in [
        ("default", igata::Options::default()),
        (
            "enabled",
            igata::Options {
                forward_invoke: vec!["invoke_iii".into()],
                ..Default::default()
            },
        ),
    ] {
        let dir = root.join(mode);
        igata::generate(Path::new("tests/guests/invoke.wat"), &dir, &options).unwrap();
        fs::write(dir.join("src/main.rs"), include_str!("fixtures/invoke.in")).unwrap();
        assert!(
            Command::new(env!("CARGO"))
                .args(["run", "--quiet", "--offline", "-j1", "--manifest-path"])
                .arg(dir.join("Cargo.toml"))
                .args(["--", mode])
                .status()
                .unwrap()
                .success(),
            "generated guest failed in {mode} mode"
        );
    }
    fs::remove_dir_all(root).unwrap();
}
