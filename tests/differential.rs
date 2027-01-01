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
    folded_cases(&mut module, &mut specs);
    assert_eq!(specs.len(), 177);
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
    // The appended script reuses the same V8 instance and adds a separate,
    // exhaustive count-residue check to the trace consumed by the native guest.
    let oracle = [include_str!("fixtures/oracle.cjs"), ROTATION_RESIDUES].join("\n");
    fs::write(dir.join("oracle.cjs"), oracle).unwrap();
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

// The generic V8 oracle has already written its 96 cases per function. Use
// disjoint count encodings at each residue; changing rotation must not depend
// on the bits above log2(width). These exports cannot change the host trace.
const ROTATION_RESIDUES: &str = r#"
{
  const extra = [];
  for (const width of [32, 64]) {
    const w = BigInt(width);
    const mask = (1n << w) - 1n;
    const x = 0x8230851381410205n & mask;
    const asArg = v => width === 32 ? Number(v) : v;
    for (const left of [true, false]) {
      const name = 'i' + width + (left ? '.rotl' : '.rotr');
      for (let r = 0n; r < w; ++r) {
        // Map each input bit to its destination, independent of the V8 op.
        let expected = 0n;
        for (let src = 0n; src < w; ++src) {
          const dst = (src + (left ? r : w - r)) % w;
          expected |= ((x >> src) & 1n) << dst;
        }
        for (const k of [r, r + w, (mask ^ (w - 1n)) | r]) {
          const actual = BigInt.asUintN(width, BigInt(guest[name](asArg(x), asArg(k))));
          if (actual !== expected) throw Error(name + ': bit placement differs at count ' + k);
          extra.push([name, x, k, expected].join(' '));
        }
      }
    }
  }
  if (extra.length !== 576) throw Error('rotation case inventory');
  fs.appendFileSync('cases.txt', '\n' + extra.join('\n'));
}
"#;

// Each constant expression is embedded in dynamic arithmetic so a changed
// stack height or an overwritten neighboring register affects the result.
fn folded_cases(module: &mut String, specs: &mut Vec<(String, u32, u32)>) {
    let mut emit = |name: String, width: u32, body: String| {
        let name = format!("fold.{name}");
        writeln!(module,"(func (export \"{name}\") (param i{width} i{width}) (result i{width}) local.get 0 {body} i{width}.xor local.get 1 i{width}.add)").unwrap();
        specs.push((name, width, width));
    };
    for width in [32, 64] {
        let ty = format!("i{width}");
        for op in "add sub mul div_s div_u rem_s rem_u and or xor shl shr_s shr_u rotl rotr"
            .split_ascii_whitespace()
        {
            emit(
                format!("{ty}.{op}"),
                width,
                format!("{ty}.const -2147483583 {ty}.const 67 {ty}.{op}"),
            );
        }
        for op in "eq ne lt_s lt_u gt_s gt_u le_s le_u ge_s ge_u".split_ascii_whitespace() {
            emit(
                format!("{ty}.{op}"),
                32,
                format!("{ty}.const -3 {ty}.const 4 {ty}.{op}"),
            );
        }
        for op in "clz ctz popcnt extend8_s extend16_s".split_ascii_whitespace() {
            emit(
                format!("{ty}.{op}"),
                width,
                format!("{ty}.const 0xdeadbeef {ty}.{op}"),
            );
        }
        emit(format!("{ty}.eqz"), 32, format!("{ty}.const 0 {ty}.eqz"));
    }
    for (name, width, body) in [
        ("wrap", 32, "i64.const -2147483649 i32.wrap_i64"),
        ("extend_s", 64, "i32.const -1 i64.extend_i32_s"),
        ("extend_u", 64, "i32.const -1 i64.extend_i32_u"),
        ("extend32_s", 64, "i64.const 0x80000000 i64.extend32_s"),
        (
            "chain",
            32,
            "i32.const 2 i32.const 3 i32.add i32.const 5 i32.const 6 i32.mul drop i32.const 1 i32.sub",
        ),
        (
            "br",
            32,
            "block (result i32) i32.const -9 i32.const 7 i32.mul br 0 i32.add i32.const 1 i32.sub end",
        ),
        (
            "join",
            32,
            "local.get 1 if (result i32) i32.const 73 i32.const 3 i32.div_s else i32.const 3 i32.const 8 i32.shl end i32.const 1 i32.sub",
        ),
        (
            "tee",
            32,
            "i32.const 2147483647 i32.const 1 i32.add local.set 0 local.get 0",
        ),
        (
            "min",
            32,
            "i32.const 0 i32.const 31 i32.shl f32.reinterpret_i32 f32.const -0 f32.min i32.reinterpret_f32",
        ),
        (
            "nearest",
            64,
            "f64.const -0.5 f64.nearest i64.reinterpret_f64",
        ),
        ("saturate", 32, "f64.const nan i32.trunc_sat_f64_s"),
        (
            "remainder",
            32,
            "i32.const -2147483648 i32.const -1 i32.rem_s",
        ),
        (
            "vector",
            32,
            "i32.const -3 i32.const 1 i32.add i32x4.splat i32.const 1 i32.const 32 i32.add i32x4.shr_s i32x4.extract_lane 3",
        ),
        (
            "shuffle",
            64,
            "v128.const i64x2 1 2 v128.const i64x2 -3 -4 i8x16.shuffle 0 1 2 3 4 5 6 7 31 30 29 28 27 26 25 24 i64x2.extract_lane 1",
        ),
        (
            "overflow",
            32,
            "local.get 0 local.get 1 call $observe drop i32.const -2147483648 i32.const -1 i32.div_s",
        ),
        (
            "zero",
            32,
            "local.get 0 local.get 1 call $observe drop i32.const 1 i32.const 0 i32.div_u drop i32.const 0",
        ),
        ("nan", 32, "f32.const nan i32.trunc_f32_s"),
        (
            "dead",
            32,
            "block (result i32) i32.const 17 br 0 i32.div_s i32.const 3 i32.const 8 i32.add drop end",
        ),
    ] {
        emit(name.into(), width, body.into());
    }
    // Place a fold and an adjacent set/get pair across separate 384-op chunks.
    let body = format!(
        "{}i32.const 42 i32.const 7 i32.add {}local.set 1 local.get 1 {}",
        "nop ".repeat(381),
        "nop ".repeat(382),
        "nop ".repeat(20)
    );
    emit("fragments".into(), 32, body);
}
