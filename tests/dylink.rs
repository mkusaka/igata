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

#[test]
fn wasm64_runpaths_weak_precedence_and_cli_match_library_output() {
    let path = std::env::temp_dir().join(format!("igata-wide-dso-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    let main = r#"(module
        (@dylink.0 (target-arch "wasm64") (needed "weak" "strong") (runtime-path "$ORIGIN/deps"))
        (type $unary (func (param i64) (result i64)))
        (import "env" "memory" (memory i64 1 4))
        (import "env" "__indirect_function_table" (table i64 1 9 funcref))
        (import "env" "__stack_pointer" (global $sp (mut i64)))
        (import "env" "__heap_base" (global $hp i64))
        (import "env" "add" (func $add (type $unary)))
        (import "GOT.func" "add" (global $fn (mut i64)))
        (import "GOT.mem" "item" (global $data (mut i64)))
        (export "add" (func $add))
        (func (export "call") (result i64)
            global.get $data i64.load global.get $fn call_indirect (type $unary))
        (func (export "layout") (result i64 i64 i64)
            global.get $sp global.get $hp global.get $data))"#;
    let weak = library(
        r#"(module (@dylink.0 (export-info "add" binding-weak))
        (func (export "add") (param i64) (result i64) unreachable))"#,
    );
    let strong = library(
        r#"(module
        (@dylink.0 (mem-info (memory 16 5)) (target-arch "wasm64"))
        (import "env" "memory" (memory i64 1 5))
        (import "env" "__memory_base" (global $base i64))
        (global (export "item") i64 (i64.const 0))
        (data (global.get $base) "\29")
        (func (export "add") (param i64) (result i64) local.get 0 i64.const 1 i64.add))"#,
    );
    let layout = Layout {
        stack_bytes: 1000,
        heap_bytes: 4096,
        spare_table_entries: 3,
    };
    let image = dylink::link(
        "pkg/main",
        &[
            ("pkg/main", &library(main)),
            ("pkg/deps/weak", &weak),
            ("pkg/deps/strong", &strong),
        ],
        layout,
    )
    .unwrap();
    fs::write(path.join("main.wat"), main).unwrap();
    fs::write(path.join("weak.wasm"), weak).unwrap();
    fs::write(path.join("strong.wasm"), strong).unwrap();
    let cli = |include_strong: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_igata"));
        cmd.current_dir(&path).args([
            "link-dylink",
            "pkg/main=main.wat",
            "--library",
            "pkg/deps/weak=weak.wasm",
            "-o",
            "program.wasm",
            "--stack-bytes",
            "1000",
            "--heap-bytes",
            "4096",
            "--spare-table-entries",
            "3",
        ]);
        if include_strong {
            cmd.args(["--library", "pkg/deps/strong=strong.wasm"]);
        }
        cmd.output().unwrap()
    };
    let failure = cli(false);
    assert!(!failure.status.success() && !path.join("program.wasm").exists());
    let success = cli(true);
    assert!(
        success.status.success(),
        "{}",
        String::from_utf8_lossy(&success.stderr)
    );
    assert_eq!(fs::read(path.join("program.wasm")).unwrap(), image.wasm);
    fs::remove_dir_all(path).unwrap();
    run(
        "wide",
        &image,
        r#"
        assert_eq!(vm.export_call(),Ok(42));
        assert_eq!(vm.export_add(8),Ok(9));
        assert_eq!(vm.invoke("layout",&[]).unwrap(),vec![1008,1040,1024]);
        assert_eq!(vm.rt.table_size_at(0),5);
    "#,
    );
}

#[test]
#[ignore = "requires Clang with a WebAssembly backend and wasm-ld"]
fn clang_position_independent_data_and_function_pointers() {
    let path = std::env::temp_dir().join(format!("igata-clang-dso-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    fs::write(
        path.join("dep.c"),
        r#"
        int field = 19;
        int inc(int value) { return value + 4; }
    "#,
    )
    .unwrap();
    fs::write(
        path.join("app.c"),
        r#"
        extern int field;
        extern int inc(int);
        static int (*volatile op)(int) = inc;
        static int *volatile saved = &field;
        int run(void) { return op(*saved) + field; }
        int update(int n) { field = n; return inc(n); }
    "#,
    )
    .unwrap();
    for target in ["wasm32", "wasm64"] {
        let compile = |files: &[&str]| {
            let status = Command::new("clang")
                .current_dir(&path)
                .arg(format!("--target={target}"))
                .args([
                    "-O2",
                    "-fPIC",
                    "-nostdlib",
                    "-Wl,--shared",
                    "-Wl,--experimental-pic",
                ])
                .args(files)
                .status()
                .unwrap();
            assert!(status.success(), "could not build {target} {files:?}");
        };
        compile(&[
            "dep.c",
            "-Wl,--export=field",
            "-Wl,--export=inc",
            "-o",
            "dep.so",
        ]);
        compile(&[
            "app.c",
            "dep.so",
            "-Wl,--export=run",
            "-Wl,--export=update",
            "-o",
            "app.so",
        ]);
        let main = fs::read(path.join("app.so")).unwrap();
        let dep = fs::read(path.join("dep.so")).unwrap();
        let image = dylink::link(
            "app.so",
            &[("app.so", &main), ("dep.so", &dep)],
            Layout::default(),
        )
        .unwrap_or_else(|e| panic!("{target}: {e}"));
        assert_eq!(image.libraries.len(), 2);
        run(
            target,
            &image,
            r#"
            assert_eq!(vm.export_run(),Ok(42));
            assert_eq!(vm.export_update(7),Ok(11));
            assert_eq!(vm.export_run(),Ok(18));
        "#,
        );
    }
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn thread_local_got_and_stack_are_initialized_once_per_agent() {
    let provider = library(
        r#"(module
        (@dylink.0 (export-info "number" tls))
        (import "env" "memory" (memory 1 6 shared))
        (global $pointer (mut i32) (i32.const 0))
        (global (export "__tls_size") i32 (i32.const 4))
        (global (export "__tls_align") i32 (i32.const 32))
        (global (export "number") i32 (i32.const 0))
        (func (export "__wasm_init_tls") (param i32)
            local.get 0 global.set $pointer
            global.get $pointer i32.const 20 i32.store)
        (func (export "bump")
            global.get $pointer global.get $pointer i32.load i32.const 1 i32.add i32.store))"#,
    );
    let client = library(
        r#"(module
        (@dylink.0 (needed "counter"))
        (import "env" "memory" (memory 1 8 shared))
        (import "env" "__stack_pointer" (global $stack (mut i32)))
        (import "env" "bump" (func $bump))
        (import "GOT.mem" "number" (global $number (mut i32)))
        (func (export "probe") (result i32 i32 i32)
            call $bump global.get $number i32.load global.get $number global.get $stack))"#,
    );
    let image = dylink::link(
        "app",
        &[("counter", &provider), ("app", &client)],
        Layout::default(),
    )
    .unwrap();
    assert_eq!(image.tls_alignment, 32);
    assert_eq!(image.tls_bytes, 4);
    assert_eq!(image.tls_base, 65536);
    run(
        "tls",
        &image,
        r#"
        assert_eq!(vm.invoke("probe",&[]).unwrap(),vec![21,65536,65536]);
        let a=vm.spawn_export("probe",&[]).unwrap();
        let b=vm.spawn_export("probe",&[]).unwrap();
        let mut children=[a.join().unwrap().unwrap(),b.join().unwrap().unwrap()];
        children.sort();
        assert_eq!(children,[vec![21,196608,196608],vec![21,327680,327680]]);
        let error=vm.spawn_export("probe",&[]).unwrap().join().unwrap();
        assert_eq!(error,Err(igata_guest::Trap::Unreachable));
        assert_eq!(vm.invoke("probe",&[]).unwrap(),vec![22,65536,65536]);
    "#,
    );
}

#[test]
fn invalid_tls_metadata_is_rejected_and_unmarked_names_do_not_initialize_agents() {
    let build = |extra: &str| {
        let module = library(&format!(
            r#"(module (@dylink.0)
            (import "env" "memory" (memory 1 4 shared))
            {extra})"#
        ));
        dylink::link("app", &[("app", &module)], Layout::default())
    };
    for extra in [
        r#"(global (export "__tls_size") (mut i32) (i32.const 4))"#,
        r#"(global (export "__tls_size") i32 (i32.const 4))
            (global (export "__tls_align") i32 (i32.const 3))"#,
        r#"(global (export "__tls_size") i32 (i32.const 4))"#,
        r#"(global (export "__tls_size") i32 (i32.const 4))
            (func (export "__wasm_init_tls") (param i64))"#,
    ] {
        assert!(build(extra).is_err(), "{extra}");
    }
    let image = build(
        r#"(global (export "__tls_size") i32 (i32.const 0))
            (global (export "__tls_align") i32 (i32.const 0))
            (func (export "__igata_prepare_agent") unreachable)
            (func (export "ping") (result i32) i32.const 42)"#,
    )
    .unwrap();
    run(
        "empty_tls",
        &image,
        r#"
        assert_eq!(vm.spawn_export("ping",&[]).unwrap().join().unwrap().unwrap(),vec![42]);
    "#,
    );
}
