use std::{fs, path::Path, process::Command};

fn options() -> igata::Options {
    igata::Options {
        forward_invoke: vec!["invoke_ji".into(), "invoke_iij".into()],
        entries: ["run_ji", "run_iij", "read_high", "swap"]
            .map(str::to_string)
            .to_vec(),
        ..Default::default()
    }
}

#[test]
fn legalized_wrappers_call_private_metered_guest_dyncalls() {
    let dir = std::env::temp_dir().join(format!("igata-legalized-invoke-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    igata::generate(
        Path::new("tests/guests/legalized_invoke.wat"),
        &dir,
        &options(),
    )
    .unwrap();
    fs::write(
        dir.join("src/main.rs"),
        include_str!("fixtures/legalized_invoke.in"),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--quiet", "--offline", "-j1", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn legalized_wrappers_require_exact_guest_dyncall_exports() {
    let root =
        std::env::temp_dir().join(format!("igata-legalized-validation-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = include_str!("guests/legalized_invoke.wat");
    for (name, signature, wrong_signature) in [
        (
            "dynCall_ji",
            "(param i32 i32) (result i32)",
            "(param i32 i32) (result i64) i64.const 0",
        ),
        (
            "dynCall_iij",
            "(param i32 i32 i32 i32) (result i32)",
            "(param i32 i32 i64) (result i32) i32.const 0",
        ),
    ] {
        let missing = fixture.replace(&format!(r#"(export "{name}")"#), "");
        let wrong = format!(
            "{} (func (export \"{name}\") {wrong_signature}))",
            missing.trim_end().strip_suffix(')').unwrap()
        );
        let imported = missing.replacen(
            "(module",
            &format!(
                r#"(module (import "host" "{name}" (func $foreign {signature}))
                    (export "{name}" (func $foreign))"#
            ),
            1,
        );
        for (label, wat) in [
            ("missing", missing),
            ("wrong", wrong),
            ("imported", imported),
        ] {
            let input = root.join(format!("{name}-{label}.wat"));
            let output = root.join(format!("{name}-{label}"));
            fs::write(&input, wat).unwrap();
            let error = igata::generate(&input, &output, &options()).unwrap_err();
            assert!(error.contains(name), "{label} {name}: {error}");
            assert!(!output.exists(), "{label} {name} left a partial guest");
        }
    }
    fs::remove_dir_all(root).unwrap();
}
