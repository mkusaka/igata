use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
struct Temp(PathBuf);
impl Temp {
    fn new(label: &str) -> Self {
        let p = std::env::temp_dir().join(format!("igata-{label}-{}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn guest_traps_survive_abort_profile() {
    let tmp = Temp::new("abort");
    let dir = &tmp.0;
    igata::compile(Path::new("tests/guests/control.wat"), dir).unwrap();
    fs::write(dir.join("src/main.rs"), include_str!("fixtures/control.in")).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_PROFILE_DEV_PANIC", "abort")
            .status()
            .unwrap()
            .success()
    );
}
#[test]
fn parallel_codegen_is_byte_identical() {
    let tmp = Temp::new("split");
    let dir = &tmp.0;
    for jobs in [1, 4] {
        let dest = dir.join(jobs.to_string());
        igata::generate(
            Path::new("tests/guests/control.wat"),
            &dest,
            &igata::Options {
                jobs,
                split: 2,
                ..Default::default()
            },
        )
        .unwrap();
    }
    for file in fs::read_dir(dir.join("1/src")).unwrap() {
        let file = file.unwrap();
        assert_eq!(
            fs::read(file.path()).unwrap(),
            fs::read(dir.join("4/src").join(file.file_name())).unwrap()
        );
    }
    assert!(dir.join("1/src/part4.rs").exists());
}
#[test]
fn rejects_bad_inputs_including_unused_code() {
    let t = Temp::new("invalid");
    let input = t.0.join("module.wat");
    let output = t.0.join("out");
    for src in [
        "(module (func i32.add))",
        "(module (func call 22))",
        "(module (table 4 2 funcref))",
        "(module (memory 1 0))",
        "(module (func (result i64) i32.const 0))",
    ] {
        fs::write(&input, src).unwrap();
        assert!(igata::compile(&input, &output).is_err(), "{src}");
    }
    fs::write(
        &input,
        "(module (func) (func (export \"a\")) (func (export \"b\")))",
    )
    .unwrap();
    igata::compile(&input, &output).unwrap();
    assert_eq!(
        fs::read_to_string(output.join("src/part0.rs"))
            .unwrap()
            .matches("fn f")
            .count(),
        1
    );
    assert!(igata::compile(&input, &t.0).is_err());
}
#[test]
fn memory64_and_multiple_memories_share_one_quota() {
    let t = Temp::new("wide");
    let input = t.0.join("wide.wat");
    let output = t.0.join("out");
    fs::write(
        &input,
        r#"(module
 (import "env" "memory" (memory 1))
 (memory $wide i64 1 4)
 (data (memory $wide) (i64.const 32) "AB")
 (func (export "copy") (result i32)
   i32.const 1 i64.const 32 i32.const 2 memory.copy 0 $wide
   i32.const 1 i32.load16_u)
 (func (export "grow") (result i64) i64.const 1 memory.grow $wide)
 (func (export "trap") (result i32) i64.const -1 i32.load $wide offset=4294967296))"#,
    )
    .unwrap();
    igata::compile(&input, &output).unwrap();
    fs::write(
        output.join("src/main.rs"),
        r#"
 use igata_guest::*;
 fn main(){
   let mut g=Instance::new((),Limits{max_pages:3,..Default::default()}).unwrap();
   assert_eq!(g.export_copy(),Ok(0x4241));
   assert_eq!(g.export_grow(),Ok(1));
   assert_eq!(g.export_grow(),Ok(-1));
   assert_eq!(g.export_trap(),Err(Trap::MemoryOutOfBounds));
   assert_eq!(g.rt.total_pages(),3);
 }
 "#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "--manifest-path"])
            .arg(output.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn split_guest_preserves_indirect_calls_and_traps() {
    let t = Temp::new("shards");
    igata::generate(
        Path::new("tests/guests/control.wat"),
        &t.0,
        &igata::Options {
            split_crates: 4,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(t.0.join("src/group3/Cargo.toml").is_file());
    fs::write(t.0.join("src/main.rs"), include_str!("fixtures/control.in")).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "--manifest-path"])
            .arg(t.0.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn exception_handlers_unwind_nested_frames() {
    let t = Temp::new("exceptions");
    igata::compile(Path::new("tests/guests/exceptions.wat"), &t.0).unwrap();
    fs::write(
        t.0.join("src/main.rs"),
        include_str!("fixtures/exception.in"),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "--manifest-path"])
            .arg(t.0.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn folding_preserves_fuel_and_runtime_traps() {
    let t = Temp::new("fold");
    let input = t.0.join("input.wat");
    let dir = t.0.join("built");
    fs::write(
        &input,
        r#"(module
   (func (export "fold") (result i32) (local i64 i64)
       i32.const -1 i32.const 2 i32.add i32.const 3 i32.mul)
   (func (export "fail") (result i32) i32.const 1 i32.const 0 i32.div_s))"#,
    )
    .unwrap();
    igata::compile(&input, &dir).unwrap();
    let source = fs::read_to_string(dir.join("src/part0.rs")).unwrap();
    assert!(!source.contains("wrapping_add"));
    assert!(source.contains("rt.tick(5)"));
    fs::write(
        dir.join("src/main.rs"),
        r#"use igata_guest::*;
 fn main(){
 let mut g=Instance::new((),Limits::default()).unwrap();
 assert_eq!(g.export_fold(),Ok(3));
 assert_eq!(g.export_fail(),Err(Trap::IntegerDivisionByZero));
 g.rt.limits.fuel=4; assert_eq!(g.export_fold(),Err(Trap::FuelExhausted));
 }"#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn packed_segments_preserve_indices_order_and_empty_ranges() {
    let tmp = Temp::new("packed");
    let input = tmp.0.join("packed.wat");
    let output = tmp.0.join("crate");
    fs::write(
        &input,
        r#"(module
        (memory 1)
        (global $vector v128 (v128.const i64x2 19 23))
        (global $alias v128 (global.get $vector))
        (global $offset i32 (i32.const 1))
        (data (i32.const 0) "abc")
        (data $passive "def")
        (data (global.get $offset) "g")
        (data (i32.const 2) "h")
        (data (i32.const 65536) "")
        (func (export "copy") i32.const 3 i32.const 0 i32.const 3 memory.init $passive)
        (func) (func) (func))"#,
    )
    .unwrap();
    igata::generate(
        &input,
        &output,
        &igata::Options {
            split: 1,
            split_crates: 8,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(fs::read(output.join("src/data.bin")).unwrap(), b"abcdefgh");
    assert!(!output.join("src/part1.rs").exists());
    fs::write(
        output.join("src/main.rs"),
        r#"
        fn main() {
            let mut guest = igata_guest::Instance::new((),Default::default()).unwrap();
            assert_eq!(guest.rt.globals, [19, 19, 1]);
            assert_eq!(guest.rt.high_globals, [23, 23, 0]);
            guest.export_copy().unwrap();
            assert_eq!(&guest.rt.memory[..6],b"aghdef");
            assert_eq!(guest.rt.data.len(),5);
            assert_eq!(guest.rt.data[1],b"def");
            assert!(guest.rt.data[2].is_empty());
        }
    "#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "--manifest-path"])
            .arg(output.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn legacy_exceptions_can_be_selected_or_pruned() {
    let tmp = Temp::new("legacy");
    let input = tmp.0.join("module.wat");
    fs::write(
        &input,
        r#"(module
      (func $old try nop catch_all nop end)
      (func (export "live") call $old)
      (func (export "independent")))"#,
    )
    .unwrap();
    let select = |name: &str| {
        igata::generate(
            &input,
            &tmp.0.join("out"),
            &igata::Options {
                entries: vec![name.into()],
                ..Default::default()
            },
        )
    };
    select("live").unwrap();
    select("independent").unwrap();
}
