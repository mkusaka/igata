use std::{fs, process::Command};

#[test]
fn generated_worker_cancels_without_losing_instance_state() {
    let dir = std::env::temp_dir().join(format!("igata-worker-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("worker.wat");
    fs::write(
        &input,
        r#"(module
        (import "env" "gate" (func $gate))
        (global $count (mut i32) (i32.const 0))
        (func (export "add") (param i32) (result i32)
          local.get 0 global.get $count i32.add global.set $count global.get $count)
        (func (export "wait") call $gate)
        (func (export "spin") call $gate loop br 0 end))"#,
    )
    .unwrap();
    let out = dir.join("out");
    igata::generate(
        &input,
        &out,
        &igata::Options {
            split: 1,
            split_crates: 2,
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(out.join("src/main.rs"), include_str!("fixtures/worker.in")).unwrap();
    let status = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(out.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .status()
        .unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(status.success());
}
