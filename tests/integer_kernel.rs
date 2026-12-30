use std::{fs, process::Command};

#[test]
#[ignore = "paired release measurements"]
fn arithmetic_countdown_cost() {
    let root = std::env::temp_dir().join(format!("igata-arith-countdown-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let input = root.join("arith.wat");
    let out = root.join("guest");
    let fixture = include_str!("fixtures/passes.wat");
    let (_, arith) = fixture.split_once("(func (export \"arith\")").unwrap();
    let arith = arith
        .trim_end()
        .strip_suffix(')')
        .unwrap()
        .replace("(param $n i32)", "(param $n i32) (param $step i32)");
    assert_eq!(arith.matches("i32.const -1 i32.add").count(), 1);
    let scalar = arith.replace("i32.const -1 i32.add", "local.get $step i32.add");
    let wat = format!("(module (func (export \"arith\"){arith}(func (export \"scalar\"){scalar})");
    fs::write(&input, wat).unwrap();
    igata::generate(
        &input,
        &out,
        &igata::Options {
            split: 1,
            ..Default::default()
        },
    )
    .unwrap();
    let batch_source = fs::read_to_string(out.join("src/part0.rs")).unwrap();
    let scalar_source = fs::read_to_string(out.join("src/part1.rs")).unwrap();
    assert!(batch_source.contains("const PER_ITER:u64=25;"));
    assert_eq!(batch_source.matches("for _ in 0..(extra+1)").count(), 1);
    assert!(batch_source.contains("rt.can_batch_without_poll()"));
    assert!(!scalar_source.contains("for _ in 0..(extra+1)"));
    assert!(!scalar_source.contains("rt.can_batch_without_poll()"));
    println!(
        "arith Rust body bytes: batch {}, scalar {}",
        batch_source.len(),
        scalar_source.len()
    );
    fs::write(
        out.join("src/main.rs"),
        include_str!("fixtures/arith_countdown_bench.in"),
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .arg("run")
        .args(["--release", "--offline", "--quiet", "-j1"])
        .arg("--manifest-path")
        .arg(out.join("Cargo.toml"))
        .status()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(status.success());
}
