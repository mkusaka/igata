use std::{fs, process::Command};

fn compile(release: bool) {
    let temp = std::env::temp_dir().join(format!("igata-spans-{}-{release}", std::process::id()));
    fs::create_dir_all(&temp).unwrap();
    let input = temp.join("spans.wat");
    let out = temp.join("out");
    let mut module = String::from("(module (memory 1 2) (memory i64 1 2) (memory 1 2 shared)");
    let mut functions = Vec::new();
    for (name, get) in [("fast", "nop local.get 0"), ("plain", "local.get 0 nop")] {
        // Moving a no-op leaves the same operands, order and block charges.
        // It separates local.get from the load in the scalar control.
        let mut body = String::new();
        for i in (0..8).rev() {
            body.push_str(&format!(" {get} i32.load offset={} i32.add", i * 4));
        }
        module.push_str(&format!(
            r#"
          (func (export "{name}") (param i32 i32) (result i32) (local i32)
            loop
                local.get 2 {body} local.set 2
                local.get 0 i32.const 32 i32.add local.set 0
                local.get 1 i32.const 1 i32.sub local.tee 1 br_if 0
            end local.get 2)"#
        ));
        let mut stores = String::new();
        let mut mixed = String::new();
        for i in (0..8).rev() {
            stores.push_str(&format!(" {get} i32.const {i} i32.store offset={}", i * 4));
            let op = ["i32.load8_s", "i32.load16_u", "i32.load", "i32.load8_u"][i % 4];
            mixed.push_str(&format!(" {get} {op} 1 offset={} i32.add", i * 4));
        }
        module.push_str(&format!(
            r#"
          (func (export "{name}store") (param i32 i32)
            loop {stores}
                local.get 0 i32.const 32 i32.add local.set 0
                local.get 1 i32.const 1 i32.sub local.tee 1 br_if 0
            end)
          (func (export "{name}mixed") (param i64 i32) (result i32) (local i32)
            loop
                local.get 2 {mixed} local.set 2
                local.get 0 i64.const 32 i64.add local.set 0
                local.get 1 i32.const 1 i32.sub local.tee 1 br_if 0
            end local.get 2)"#
        ));
        for width in [
            "i32.load8_s",
            "i32.load8_u",
            "i32.load16_s",
            "i32.load16_u",
            "i32.load",
            "i64.load8_s",
            "i64.load8_u",
            "i64.load16_s",
            "i64.load16_u",
            "i64.load32_s",
            "i64.load32_u",
            "i64.load",
            "f32.load",
            "f64.load",
        ] {
            let ty = &width[..3];
            let id = width.replace('.', "_");
            let store = match ty {
                "i32" => "i32.store16",
                "i64" => "i64.store32",
                "f32" => "f32.store",
                _ => "f64.store",
            };
            module.push_str(&format!(
                r#"
              (func (export "{name}{id}") (param i64 {ty}) (result i64 {ty})
                {get} i64.load 1 offset=24
                {get} local.get 1 {store} 1 offset=9
                {get} {width} 1 offset=9)"#
            ));
            if name == "fast" {
                functions.push(id);
            }
        }
    }
    module.push_str(
        r#"
        (func (export "mutate") (param i32 i32) (result i32)
          local.get 0 i32.load offset=16
          local.get 1 local.set 0
          local.get 0 i32.load i32.add)
        (func (export "shared") (param i32) (result i32)
          local.get 0 i32.load 2 offset=16
          local.get 0 i32.load 2 i32.add)
        (func (export "growing") (param i32) (result i32)
          local.get 0 i32.load8_u offset=6
          i32.const 1 memory.grow drop
          local.get 0 i32.load8_u i32.add)
        (func (export "effects") (param i32) (result i32)
          local.get 0 i32.const 27 i32.store
          local.get 0 i32.load offset=4)
        (func (export "dead") (param i32)
          unreachable local.get 0 i32.load offset=16 drop local.get 0 i32.load drop))"#,
    );
    fs::write(&input, module).unwrap();
    igata::compile(&input, &out).unwrap();
    let source = fs::read_dir(out.join("src"))
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("part"))
        .map(|p| fs::read_to_string(p).unwrap())
        .collect::<String>();
    assert_eq!(source.matches("Runtime::checked_window(").count(), 17);
    let driver = include_str!("fixtures/private_spans.in")
        .replace("/* functions */", &format!("{functions:?}"))
        .replace("/* timing */", if release { "true" } else { "false" });
    fs::write(out.join("src/main.rs"), driver).unwrap();
    let mut cargo = Command::new(env!("CARGO"));
    if release {
        cargo.args(["run", "--release"]);
    } else {
        cargo.arg("run");
    }
    assert!(
        cargo
            .args(["--offline", "--quiet", "--manifest-path"])
            .arg(out.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(temp).unwrap();
}

#[test]
fn checked_windows_keep_original_traps_and_stores() {
    compile(false);
}
#[test]
#[ignore = "paired release measurements"]
fn private_load_window_cost() {
    compile(true);
}
