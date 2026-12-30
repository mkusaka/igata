use std::{fs, process::Command};

#[test]
#[ignore = "paired release measurements"]
fn wide_fill_cost() {
    measure_fills(false);
}

#[test]
#[ignore = "paired release measurements"]
fn wide_counter_fill_cost() {
    measure_fills(true);
}

fn measure_fills(wide_counter: bool) {
    let (index, memory, nonzero, cost) = if wide_counter {
        ("i64", "(memory i64 1)", "i64.eqz i32.eqz", 14)
    } else {
        ("i32", "(memory 1)", "", 12)
    };
    let temp_name = format!("igata-wide-fill-{index}-{}", std::process::id());
    let root = std::env::temp_dir().join(temp_name);
    fs::create_dir(&root).unwrap();
    let input = root.join("fill.wat");
    let out = root.join("guest");
    let mut wat = format!("(module {memory}");
    let unit = format!("{index}.const 1");
    for (pattern, value) in [
        ("repeated", "0xabababababababab"),
        ("patterned", "0x0123456789abcdef"),
    ] {
        for (width, store) in [(2, "i64.store16"), (4, "i64.store32"), (8, "i64.store")] {
            // The parameter keeps the scalar control's decrement out of the
            // batch matcher while preserving the instruction count.
            for (kind, decrement) in [("batch", unit.as_str()), ("scalar", "local.get 2")] {
                wat.push_str(&format!(
                    r#"
                    (func (export "{kind}_{pattern}_{width}") (param {index} {index} {index}) (result {index})
                        loop
                            local.get 0 i64.const {value} {store} offset=3
                            local.get 0 {index}.const {width} {index}.add local.set 0
                            local.get 1 {decrement} {index}.sub local.tee 1 {nonzero} br_if 0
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
    let poll = format!("rt.tick(64*{cost})");
    assert_eq!(source.matches(poll.as_str()).count(), 6);
    fs::write(
        out.join("src/main.rs"),
        include_str!("fixtures/wide_fill_bench.in").replace("@INDEX@", index),
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .arg("run")
        .args(["--release", "--offline", "--quiet", "--manifest-path"])
        .arg(out.join("Cargo.toml"))
        .status()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(status.success());
}
