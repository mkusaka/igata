#![cfg(feature = "components")]

use igata::component::link_core;
use std::{fs, process::Command};

#[test]
fn link_transitive_memory_and_table() {
    let source = wat::parse_str(
        r#"(module
      (memory (export "data") 1 4)
      (table (export "calls") 1 funcref)
      (data (i32.const 0) "\2a")
      (func $read (result i32) i32.const 0 i32.load8_u)
      (elem (i32.const 0) func $read))"#,
    )
    .unwrap();
    let relay = wat::parse_str(
        r#"(module
      (import "source" "data" (memory 1))
      (import "source" "calls" (table 1 funcref))
      (export "memory" (memory 0))
      (export "dispatch" (table 0)))"#,
    )
    .unwrap();
    let consumer = wat::parse_str(
        r#"(module
      (type $ty (func (result i32)))
      (import "relay" "memory" (memory 1))
      (import "relay" "dispatch" (table 1 funcref))
      (func (export "roundtrip") (param i32)(result i32 i32)
         i32.const 0 call_indirect (type $ty)
         i32.const 0 local.get 0 i32.store8
         i32.const 0 call_indirect (type $ty)))"#,
    )
    .unwrap();
    assert!(link_core(&[("relay", &relay)], &consumer).is_err());
    let bytes = link_core(&[("source", &source), ("relay", &relay)], &consumer).unwrap();
    let dir = std::env::temp_dir().join(format!("igata-linked-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("guest.wasm");
    fs::write(&file, bytes).unwrap();
    let out = dir.join("out");
    igata::compile(&file, &out).unwrap();
    fs::write(
        out.join("src/main.rs"),
        r#"use igata_guest::{Instance,Limits};
    fn main(){
        let mut m=Instance::new((), Limits::default()).unwrap();
        assert_eq!(m.export_roundtrip(17).unwrap(),(42,17));
        assert_eq!(m.export_roundtrip(0).unwrap(),(17,0));
    }"#,
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .current_dir(out)
        .args(["run", "--quiet", "--offline"])
        .status()
        .unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(status.success());
}

#[test]
fn dynamic_function_types_do_not_hide_invalid_non_function_imports() {
    let source = wat::parse_str(
        r#"(module
      (func (export "f"))
      (memory (export "mem") 2 4)
      (global (export "g") i32 (i32.const 7))
      (table (export "table") 2 4 funcref))"#,
    )
    .unwrap();
    let relay = wat::parse_str(
        r#"(module
      (func (import "source" "f")) (export "f" (func 0)))"#,
    )
    .unwrap();
    let providers = [("source", source.as_slice()), ("relay", relay.as_slice())];
    let check = |imports: &str| {
        let consumer = wat::parse_str(format!(
            r#"(module
          (type $f (func))
          (import "relay" "f" (func (exact (type $f))))
          {imports})"#
        ))
        .unwrap();
        link_core(&providers, &consumer).is_ok()
    };
    assert!(check(
        r#"(memory (import "source" "mem") 1 5)
        (table (import "source" "table") 1 funcref)
        (global (import "source" "g") i32)"#
    ));
    for bad in [
        r#"(memory (import "source" "mem") 1 3)"#,
        r#"(memory (import "source" "mem") 3)"#,
        r#"(table (import "source" "table") 1 externref)"#,
        r#"(global (import "source" "g") (mut i32))"#,
    ] {
        assert!(!check(bad));
    }
}

#[test]
fn starts_observe_only_preceding_active_segments() {
    let a = wat::parse_str(
        r#"(module
      (memory (export "m") i64 1)
      (table (export "t") i64 1 funcref)
      (global $saved (export "g") (mut i32) i32.const 0)
      (data (i64.const 0) "\07")
      (func $first (result i32) i32.const 5)
      (elem (i64.const 0) func $first)
      (func $start
        i64.const 0 i32.load8_u
        i64.const 0 call_indirect (result i32)
        i32.add global.set $saved)
      (start $start))"#,
    )
    .unwrap();
    let b = wat::parse_str(
        r#"(module
      (import "a" "m" (memory i64 1))
      (import "a" "t" (table i64 1 funcref))
      (import "a" "g" (global $saved (mut i32)))
      (data "passive")
      (data (i64.const 0) "\14")
      (func $second (result i32) i32.const 10)
      (elem declare func $second)
      (elem (i64.const 0) funcref (ref.func $second))
      (func $start
        global.get $saved i64.const 0 i32.load8_u i32.add
        i64.const 0 call_indirect (result i32)
        i32.add global.set $saved)
      (start $start)
      (func (export "answer") (result i32) global.get $saved)
      (func (export "dropped") i64.const 0 i32.const 0 i32.const 1 memory.init 1))"#,
    )
    .unwrap();
    let bytes = link_core(&[("a", &a)], &b).unwrap();
    let dir = std::env::temp_dir().join(format!("igata-ordered-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("linked.wasm");
    fs::write(&input, bytes).unwrap();
    let out = dir.join("out");
    igata::compile(&input, &out).unwrap();
    fs::write(
        out.join("src/main.rs"),
        r#"use igata_guest::{Instance,Limits};
      fn main(){
        let mut vm=Instance::new((),Limits::default()).unwrap();
        assert_eq!(vm.export_answer(),Ok(42));
        assert!(vm.export_dropped().is_err());
      }"#,
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .current_dir(out)
        .args(["run", "--offline", "--quiet"])
        .status()
        .unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(status.success());
}

#[test]
fn staged_growth_guards_precede_segments_and_keep_prior_effects() {
    use igata::component::link_core_store;
    let owner = wat::parse_str(
        r#"(module
        (memory (export "m") 1 4)
        (table (export "t") 1 4 funcref)
        (func (export "grow-m") i32.const 1 memory.grow drop)
        (func (export "grow-t") ref.null func i32.const 1 table.grow drop)
        (func (export "read") (result i32) i32.const 0 i32.load8_u))"#,
    )
    .unwrap();
    let later = wat::parse_str(
        r#"(module
        (import "a" "m" (memory 2 4))
        (import "a" "t" (table 2 4 funcref))
        (data (i32.const 0) "\2a")
        (func $trap unreachable) (start $trap))"#,
    )
    .unwrap();
    assert!(link_core(&[("a", &owner)], &later).is_err());
    let store = link_core_store(&[("a", &owner), ("b", &later)]).unwrap();
    assert_eq!(store.initializers, [None, Some("init/1".into())]);
    let dir = std::env::temp_dir().join(format!("igata-stage-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("store.wasm");
    fs::write(&input, store.module).unwrap();
    let out = dir.join("out");
    igata::compile(&input, &out).unwrap();
    fs::write(
        out.join("src/main.rs"),
        r#"use igata_guest::{Instance,Limits,Trap};
        fn main() {
            for mask in 0..4 {
                let mut vm = Instance::new((), Limits::default()).unwrap();
                if mask & 1 != 0 { vm.invoke("0/grow-m", &[]).unwrap(); }
                if mask & 2 != 0 { vm.invoke("0/grow-t", &[]).unwrap(); }
                assert_eq!(vm.invoke("init/1", &[]), Err(Trap::Unreachable));
                assert_eq!(vm.invoke("0/read", &[]).unwrap(), [if mask == 3 { 42 } else { 0 }]);
            }
        }"#,
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .current_dir(out)
        .args(["run", "--offline", "--quiet"])
        .status()
        .unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(status.success());
}
