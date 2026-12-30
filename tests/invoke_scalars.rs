use std::{fs, process::Command};

#[test]
fn cli_forwards_void_and_float_calls_across_split_crates() {
    let dir = std::env::temp_dir().join(format!("igata-scalar-wrappers-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("scalar.wat");
    let guest = dir.join("guest");
    fs::write(
        &input,
        r#"(module
            (import "env" "invoke_v" (func $void (param i32)))
            (import "env" "invoke_dfd" (func $mix (param i32 f32 f64) (result f64)))
            (table 2 funcref)
            (elem (i32.const 0) $step $sum)
            (global $n (mut i32) (i32.const 0))
            (func $step i32.const 42 global.set $n)
            (func $sum (param f32 f64) (result f64)
              local.get 0 f64.promote_f32 local.get 1 f64.add
              global.get $n f64.convert_i32_u f64.add)
            (func (export "calc") (result f64)
              i32.const 0 call $void
              i32.const 1 f32.const 0.25 f64.const 0.5 call $mix))"#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO_BIN_EXE_igata"))
            .arg("compile")
            .arg(&input)
            .arg("-o")
            .arg(&guest)
            .args([
                "--forward-invoke",
                "invoke_v",
                "--forward-invoke",
                "invoke_dfd",
                "--split-crates",
                "3",
                "--split",
                "1",
                "--entry",
                "calc"
            ])
            .status()
            .unwrap()
            .success()
    );
    fs::write(
        guest.join("src/main.rs"),
        r#"fn main() {
        let mut instance = igata_guest::Instance::new((), Default::default()).unwrap();
        assert_eq!(instance.export_calc(), Ok(42.75));
    }"#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--quiet", "--offline", "--manifest-path"])
            .arg(guest.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}
