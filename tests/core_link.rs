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
