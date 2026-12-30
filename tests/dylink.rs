#![cfg(feature = "components")]

use igata::dylink::{self, Image, Layout};
use std::{fs, process::Command};

fn run(label: &str, image: &Image, assertions: &str) {
    let temp = std::env::temp_dir().join(format!("igata-dylink-{label}-{}", std::process::id()));
    fs::create_dir_all(&temp).unwrap();
    let input = temp.join("program.wasm");
    fs::write(&input, &image.wasm).unwrap();
    let out = temp.join("out");
    igata::compile(&input, &out).unwrap();
    fs::write(
        out.join("src/main.rs"),
        format!(
            r#"
use igata_guest::{{Instance,Limits}};
fn main() {{
    let mut vm=Instance::new((),Limits::default()).unwrap();
    {assertions}
}}"#
        ),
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

fn library(text: &str) -> Vec<u8> {
    wat::parse_str(text).unwrap()
}

#[test]
fn resolves_cycles_and_relocates_shared_memory_and_table_before_constructors() {
    let dep = library(
        r#"(module
        (@dylink.0 (mem-info (memory 16 4) (table 1 1)) (needed "main"))
        (import "env" "memory" (memory 1 4))
        (import "env" "__indirect_function_table" (table 1 8 funcref))
        (import "env" "__memory_base" (global $base i32))
        (import "env" "__table_base" (global $table i32))
        (import "env" "callback" (func $callback (param i32) (result i32)))
        (global (export "value") i32 (i32.const 4))
        (data (global.get $base) "\00\00\00\00\05")
        (func $plus (export "plus") (param i32) (result i32)
            global.get $base i32.load offset=4 local.get 0 i32.add call $callback)
        (elem (global.get $table) func $plus)
        (func (export "__wasm_apply_data_relocs")
            global.get $base global.get $base i32.load offset=4 i32.const 1 i32.add i32.store offset=4)
        (func (export "__wasm_call_ctors")
            global.get $base global.get $base i32.load offset=4 i32.const 4 i32.add i32.store offset=4))"#,
    );
    let main = library(
        r#"(module
        (@dylink.0 (mem-info (memory 8 5)) (needed "lib.so" "lib.so")
            (import-info "GOT.mem" "optional" binding-weak undefined)
            (import-info "env" "missing" binding-weak undefined))
        (type $word (func (param i32) (result i32)))
        (import "env" "memory" (memory 1 3))
        (import "env" "__indirect_function_table" (table 1 9 funcref))
        (import "env" "__memory_base" (global $base i32))
        (import "env" "__stack_pointer" (global $sp (mut i32)))
        (import "env" "plus" (func $plus (type $word)))
        (import "GOT.mem" "value" (global $data (mut i32)))
        (import "GOT.func" "plus" (global $p (mut i32)))
        (import "GOT.mem" "optional" (global $weak (mut i32)))
        (import "env" "missing" (func $missing))
        (export "memory" (memory 0))
        (export "table" (table 0))
        (export "stack" (global $sp))
        (func (export "callback") (type $word) local.get 0 i32.const 1 i32.add)
        (func (export "__wasm_apply_data_relocs")
            global.get $data global.get $data i32.load i32.const 2 i32.add i32.store)
        (func $start
            global.get $data i32.load i32.const 8 i32.ne if unreachable end
            global.get $data i32.const 24 i32.store)
        (start $start)
        (func (export "__wasm_call_ctors")
            global.get $data global.get $data i32.load i32.const 8 i32.add i32.store)
        (func (export "direct") (result i32) i32.const 5 call $plus)
        (func (export "indirect") (result i32) i32.const 5 global.get $p call_indirect (type $word))
        (func (export "element") (result i32) i32.const 5 i32.const 2 call_indirect (type $word))
        (func (export "weak") (result i32) global.get $weak)
        (func (export "absent") call $missing)
        (func (export "base") (result i32) global.get $base)
        (func (export "grow") (result i32) i32.const 1 memory.grow))"#,
    );
    let image = dylink::link(
        "main",
        &[("main", &main), ("lib.so", &dep)],
        Layout::default(),
    )
    .unwrap();
    assert_eq!(image.libraries.len(), 2);
    assert_eq!(image.libraries[0].0, "lib.so");
    assert_eq!(image.libraries[0].1.table_base, 2);
    assert_eq!(image.libraries[1].1.memory_base, 65568);
    assert_eq!(image.heap_base, 65584);
    run(
        "cycle",
        &image,
        r#"
        assert_eq!(vm.export_direct(),Ok(42));
        assert_eq!(vm.export_indirect(),Ok(42));
        assert_eq!(vm.export_element(),Ok(42));
        assert_eq!(vm.export_weak(),Ok(0));
        assert_eq!(vm.export_absent(),Err(igata_guest::Trap::Unreachable));
        assert_eq!(vm.export_base(),Ok(65568));
        assert_eq!(vm.export_grow(),Ok(2));
        assert_eq!(vm.export_grow(),Ok(-1));
    "#,
    );
}

#[test]
fn rejects_bad_dependency_graphs_symbols_limits_and_initializers() {
    let plain = library("(module)");
    let root = library(r#"(module (@dylink.0 (needed "other")))"#);
    let call = |bytes: &[u8], other: &[u8]| {
        dylink::link(
            "entry",
            &[("entry", bytes), ("other", other)],
            Layout::default(),
        )
    };
    assert!(call(&plain, &root).is_err());
    assert!(call(&root, &plain).is_err());
    assert!(dylink::link("entry", &[("entry", &root)], Layout::default()).is_err());
    assert!(
        dylink::link(
            "entry",
            &[("entry", &root), ("entry", &root)],
            Layout::default()
        )
        .is_err()
    );
    for (meta, body) in [
        ("(mem-info (memory 1 64))", ""),
        (
            "(mem-info (memory 1 0))",
            r#"(import "env" "memory" (memory 1 1))"#,
        ),
        (
            "(mem-info (table 2 0))",
            r#"(import "env" "__indirect_function_table" (table 1 2 funcref))"#,
        ),
        ("", r#"(import "env" "unresolved" (func))"#),
        ("", r#"(import "GOT.func" "unresolved" (global (mut i32)))"#),
        ("", r#"(import "GOT.mem" "address" (global i32))"#),
        ("", r#"(func (export "__wasm_call_ctors") (param i32))"#),
        ("", "(memory 1)"),
        ("", "(table 1 funcref)"),
    ] {
        let dep = library(&format!("(module (@dylink.0 {meta}) {body})"));
        assert!(call(&root, &dep).is_err(), "{meta} {body}");
    }
    let root = library(
        r#"(module (@dylink.0 (needed "other"))
        (import "env" "f" (func (param i32))))"#,
    );
    let hidden = library(
        r#"(module (@dylink.0 (export-info "f" visibility-hidden))
        (func (export "f") (param i32)))"#,
    );
    let wrong = library(r#"(module (@dylink.0) (func (export "f") (param i64)))"#);
    assert!(call(&root, &hidden).is_err());
    assert!(call(&root, &wrong).is_err());
}
