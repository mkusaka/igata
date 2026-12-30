use std::{fs, path::Path, process::Command};

#[test]
fn typed_handlers_keep_nested_rethrows_and_delegate_targets_in_abort_builds() {
    let root = std::env::temp_dir().join(format!("igata-legacy-cleanup-{}", std::process::id()));
    let input = Path::new("tests/guests/legacy_cleanup.wat");
    for split_crates in [1, 3] {
        let out = root.join(format!("out{split_crates}"));
        igata::generate(
            input,
            &out,
            &igata::Options {
                split_crates,
                split: 1,
                ..Default::default()
            },
        )
        .unwrap();
        fs::write(
            out.join("src/main.rs"),
            r#"
use igata_guest::{Instance, Limits, Trap};
fn main() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    assert_eq!(vm.export_dead(), Ok(37));
    assert_eq!(vm.export_runs(), Ok(0));
    assert_eq!(vm.export_outer(0), Ok(42));
    assert_eq!(vm.export_outer(1), Ok(43));
    assert_eq!(vm.export_inner(), Ok(270));
    assert_eq!(vm.export_runs(), Ok(3));
    assert_eq!(vm.export_skip(), Ok(22));
    for fuel in 0..64 {
        vm.rt.limits.fuel = fuel;
        assert!(matches!(vm.export_outer(1), Err(Trap::FuelExhausted) | Ok(43)));
        vm.rt.limits.fuel = 512;
        assert_eq!(vm.export_outer(1), Ok(43));
    }
}
"#,
        )
        .unwrap();
        let flags = std::env::var("RUSTFLAGS").unwrap_or_default();
        assert!(
            Command::new(env!("CARGO"))
                .args(["run", "--quiet", "--offline", "--manifest-path"])
                .arg(out.join("Cargo.toml"))
                .env("RUSTFLAGS", format!("{flags} -Dwarnings"))
                .env("CARGO_PROFILE_DEV_PANIC", "abort")
                .status()
                .unwrap()
                .success()
        );
    }
    fs::remove_dir_all(root).unwrap();
}
