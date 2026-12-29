//! Differential test of generated native Rust against V8's WebAssembly implementation.
use std::{fmt::Write, fs, process::Command};

#[test]
fn generated_crate_matches_v8() {
    let mut module = String::from(
        r#"(module
      (import "env" "observe" (func $observe (param i32 i32) (result i32)))
      (memory (export "bytes") 1)
      (global $state (export "state") (mut i32) (i32.const 0))
      (func (export "memory") (param i32 i32) (result i32)
        local.get 0 local.get 1 i32.store align=1
        local.get 0 i32.load16_s offset=1 align=1)
      (func $mix (param i32 i32) (result i32)
        local.get 0 local.get 1 i32.xor i32.const 7 i32.rotl)
      (func (export "loop") (param i32 i32) (result i32)
        local.get 1 i32.const 31 i32.and local.set 1
        block loop
          local.get 1 i32.eqz br_if 1
          local.get 0 local.get 1 call $mix local.set 0
          local.get 1 i32.const 1 i32.sub local.set 1 br 0
        end end
        local.get 0 global.get $state call $observe global.set $state
        local.get 0 i32.const 65532 i32.and global.get $state i32.store
        local.get 0)
    "#,
    );
    let mut specs = vec![("memory".to_string(), 32, 32), ("loop".to_string(), 32, 32)];
    let mut add = |op: String, src: &str, dst: &str, arity: u32| {
        let input = if src.ends_with("32") { 32 } else { 64 };
        let output = if dst.ends_with("32") { 32 } else { 64 };
        let name = format!("{dst}.{op}");
        writeln!(
            module,
            "(func (export \"{name}\") (param i{input} i{input}) (result i{output})"
        )
        .unwrap();
        for i in 0..arity {
            writeln!(module, "local.get {i}").unwrap();
            if src.starts_with('f') {
                writeln!(module, "{src}.reinterpret_i{input}").unwrap()
            }
        }
        writeln!(module, "{name}").unwrap();
        if dst.starts_with('f') {
            writeln!(module, "i{output}.reinterpret_{dst}").unwrap()
        }
        module.push_str(")\n");
        specs.push((name, input, output));
    };
    for int in ["i32", "i64"] {
        for op in "add sub mul div_u div_s rem_s rem_u and or xor shl shr_s shr_u rotl rotr"
            .split_ascii_whitespace()
        {
            add(op.into(), int, int, 2);
        }
        for op in "clz ctz popcnt extend8_s extend16_s".split_ascii_whitespace() {
            add(op.into(), int, int, 1);
        }
        for float in ["f32", "f64"] {
            for suffix in ["s", "u"] {
                add(format!("trunc_{float}_{suffix}"), float, int, 1);
                add(format!("trunc_sat_{float}_{suffix}"), float, int, 1);
                add(format!("convert_{int}_{suffix}"), int, float, 1);
            }
        }
    }
    for float in ["f32", "f64"] {
        for op in "add sub mul div min max copysign".split_ascii_whitespace() {
            add(op.into(), float, float, 2)
        }
        for op in "abs neg ceil floor trunc nearest sqrt".split_ascii_whitespace() {
            add(op.into(), float, float, 1)
        }
    }
    add("demote_f64".into(), "f64", "f32", 1);
    add("promote_f32".into(), "f32", "f64", 1);
    module.push(')');
    let dir = std::env::temp_dir().join(format!("igata-diff-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("input.wasm");
    fs::write(&input, wat::parse_str(&module).unwrap()).unwrap();
    let out = dir.join("guest");
    igata::generate(
        &input,
        &out,
        &igata::Options {
            split: 13,
            jobs: 3,
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(dir.join("spec.json"), serde_json::to_vec(&specs).unwrap()).unwrap();
    fs::write(dir.join("oracle.cjs"), include_str!("fixtures/oracle.cjs")).unwrap();
    assert!(
        Command::new("node")
            .arg("oracle.cjs")
            .current_dir(&dir)
            .status()
            .expect("install Node.js to run the V8 oracle")
            .success()
    );
    fs::rename(dir.join("cases.txt"), out.join("cases.txt")).unwrap();
    fs::write(out.join("src/main.rs"), include_str!("fixtures/check.in")).unwrap();
    let mut cargo = Command::new(env!("CARGO"));
    cargo
        .args(["run", "--quiet", "--offline"])
        .arg("--manifest-path")
        .arg(out.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", dir.join("target"));
    if !cfg!(debug_assertions) {
        cargo.arg("--release");
    }
    assert!(cargo.status().unwrap().success());
    fs::remove_dir_all(dir).unwrap();
}
