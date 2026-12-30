use std::{fs, process::Command};

#[test]
#[ignore = "paired release measurements"]
fn wide_fill_cost() {
    let root = std::env::temp_dir().join(format!("igata-wide-fill-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let input = root.join("fill.wat");
    let out = root.join("guest");
    let mut wat = String::from("(module (memory 1)");
    for (pattern, value) in [
        ("repeated", "0xabababababababab"),
        ("patterned", "0x0123456789abcdef"),
    ] {
        for (width, store) in [(2, "i64.store16"), (4, "i64.store32"), (8, "i64.store")] {
            // The parameter keeps the scalar control's decrement out of the
            // batch matcher while preserving the instruction count.
            for (kind, decrement) in [("batch", "i32.const 1"), ("scalar", "local.get 2")] {
                wat.push_str(&format!(
                    r#"
                    (func (export "{kind}_{pattern}_{width}") (param i32 i32 i32) (result i32)
                        loop
                            local.get 0 i64.const {value} {store} offset=3
                            local.get 0 i32.const {width} i32.add local.set 0
                            local.get 1 {decrement} i32.sub local.tee 1 br_if 0
                        end local.get 0)"#
                ));
            }
        }
    }
    wat.push(')');
    fs::write(&input, wat).unwrap();
    igata::compile(&input, &out).unwrap();
    let source = fs::read_dir(out.join("src"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension().is_some_and(|ext| ext == "rs")
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("part"))
        })
        .map(|path| fs::read_to_string(path).unwrap())
        .collect::<String>();
    assert_eq!(
        source.matches("let writable=len.saturating_sub(d)").count(),
        6
    );
    for width in [2, 4, 8] {
        let chunks = format!(".chunks_exact_mut({width})");
        assert_eq!(source.matches(chunks.as_str()).count(), 2);
    }
    // Each batched export contains a one-span path and a polling path.
    assert_eq!(source.matches(".fill(byte as u8)").count(), 6);
    fs::write(
        out.join("src/main.rs"),
        include_str!("fixtures/wide_fill_bench.in"),
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .args(["run", "--release", "--offline", "--quiet", "--manifest-path"])
        .arg(out.join("Cargo.toml"))
        .status()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(status.success());
}
