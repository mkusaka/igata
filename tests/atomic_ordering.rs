use std::{fmt::Write, fs, process::Command};

#[test]
fn ordered_dynamic_bodies_match_generated_code_and_integer_model() {
    let temp = std::env::temp_dir().join(format!("igata-order-{}", std::process::id()));
    fs::create_dir_all(&temp).unwrap();
    let input = temp.join("order.wat");
    let mut module = String::from(
        r#"(module
          (type $sig (func (param i64 i64 i64) (result i64)))
          (memory $code 1)
          (memory $low 1 1 shared)
          (memory $high i64 1 1 shared)
          (env $scope (memory $code $low $high))
          (func (export "dynamic") (param i64 i64 i64 i32) (result i64)
            local.get 0 local.get 1 local.get 2
            i32.const 0 local.get 3 func.new $code $sig $scope call_ref $sig)"#,
    );
    let mut index = 0;
    for action in [
        "load", "store", "add", "sub", "and", "or", "xor", "xchg", "cmpxchg",
    ] {
        for (kind, width) in [
            ("i32", ""),
            ("i64", ""),
            ("i32", "8"),
            ("i32", "16"),
            ("i64", "8"),
            ("i64", "16"),
            ("i64", "32"),
        ] {
            let suffix = if width.is_empty() { "" } else { "_u" };
            let instruction = match action {
                "load" => format!("load{width}{suffix}"),
                "store" => format!("store{width}"),
                _ => format!("rmw{width}.{action}{suffix}"),
            };
            for (mem, wrap_address, order) in [(1, "i32.wrap_i64", "acqrel"), (2, "", "seqcst")] {
                let wrap = if kind == "i32" { "i32.wrap_i64" } else { "" };
                let result = match (action, kind) {
                    ("store", _) => "i64.const 0",
                    (_, "i32") => "i64.extend_i32_u",
                    _ => "",
                };
                write!(
                    module,
                    r#"
                    (func (export "a{mem}_{index}") (type $sig)
                        local.get 0 {wrap_address} "#
                )
                .unwrap();
                if action != "load" {
                    write!(module, "local.get 1 {wrap} ").unwrap();
                }
                if action == "cmpxchg" {
                    write!(module, "local.get 2 {wrap} ").unwrap();
                }
                writeln!(
                    module,
                    "{kind}.atomic.{instruction} {mem} offset=128 {order} {result})"
                )
                .unwrap();
            }
            index += 1;
        }
    }
    module.push(')');
    fs::write(&input, module).unwrap();
    let out = temp.join("out");
    igata::compile(&input, &out).unwrap();
    fs::write(
        out.join("src/main.rs"),
        include_str!("fixtures/atomic_ordering.in"),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1"])
            .current_dir(out)
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(temp).unwrap();
}
