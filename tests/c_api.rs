use std::{fs, path::PathBuf};
#[cfg(all(target_os = "linux", target_env = "gnu"))]
use std::{path::Path, process::Command};

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("igata-c-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn rejects_unsupported_abis_before_publication() {
    let tmp = Temp::new("unsupported");
    let input = tmp.0.join("guest.wat");
    let out = tmp.0.join("out");
    for module in [
        r#"(module (import "env" "m" (table 1 anyref)) (func (export "foo")))"#,
        r#"(module (import "env" "f" (func (param anyref))) (func (export "foo")))"#,
        r#"(module (func (export "ref") (result structref) ref.null struct))"#,
        "(module (memory 1))",
        &format!(
            "(module (func (export \"long\") (param {})))",
            "i32 ".repeat(65)
        ),
    ] {
        fs::write(&input, module).unwrap();
        assert!(igata::c_api::generate(&input, &out).is_err());
        assert!(!out.exists());
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn c_and_cpp_link_the_same_standalone_archive() {
    link("c_api");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn callbacks_preserve_slot_order_and_check_results() {
    link("c_api_imports");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn global_table_tag_and_memory_exports_share_guest_state() {
    link("c_api_resources");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn standard_c_api_aot_lifecycle_and_callback_ownership() {
    link("c_api_module");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn references_round_trip_through_start_callbacks_globals_and_tables() {
    link("c_api_refs");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn global_imports_share_live_cells_across_instances_and_callbacks() {
    link("c_api_globals");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn imported_memories_alias_before_data_segments_and_across_callbacks() {
    link("c_api_memories");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn guest_memory_exports_link_across_instances_and_charge_each_alias() {
    link("c_api_memory_links");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn guest_global_exports_alias_across_instantiation_and_dynamic_atomics() {
    link("c_api_global_links");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn imported_tables_alias_through_bulk_ops_and_indirect_calls() {
    link("c_api_tables");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn guest_table_exports_preserve_function_identity_and_live_quotas() {
    link("c_api_table_links");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn tag_imports_use_runtime_identity_for_catches_and_host_throws() {
    link("c_api_tags");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn foreign_references_keep_store_metadata_across_guest_roots_and_callbacks() {
    link("c_api_foreign");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn trap_trace_retains_instances_and_identifies_original_wasm_instructions() {
    link("c_api_trace");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn reference_global_imports_keep_local_identity_across_aliases() {
    link("c_api_ref_globals");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn shared_globals_serialize_atomic_updates_across_instances_and_dynamic_bodies() {
    link("c_api_shared_globals");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn standalone_native_functions_cross_tables_globals_and_typed_calls() {
    link("c_api_callbacks");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn guest_exports_bind_other_instances_and_preserve_nested_traces() {
    link("c_api_link");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn link(name: &str) {
    let tmp = Temp::new(name);
    let path = format!("tests/guests/{name}.wat");
    let input = Path::new(&path);
    let out = tmp.0.join("out");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_igata"))
            .arg("capi")
            .arg(input)
            .arg("-o")
            .arg(&out)
            .status()
            .unwrap()
            .success()
    );
    let dir = out.join("capi");
    let target = dir.join("target");
    assert!(
        Command::new(env!("CARGO"))
            .args(["build", "--quiet", "--offline", "-j1", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", &target)
            .status()
            .unwrap()
            .success()
    );
    for (tool, file, std) in [("cc", "c", "-std=c11"), ("c++", "cpp", "-std=c++17")] {
        let exe = tmp.0.join(format!("test-{file}"));
        assert!(
            Command::new(tool)
                .args([
                    std,
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-pedantic",
                    "-fuse-ld=mold",
                    "-I"
                ])
                .arg(&dir)
                .arg(format!("tests/fixtures/{name}.{file}"))
                .arg(target.join("debug/libigata_c_api.a"))
                .args(["-ldl", "-lpthread", "-lm", "-o"])
                .arg(&exe)
                .status()
                .unwrap()
                .success()
        );
        let binary = tmp.0.join("original.wasm");
        if matches!(
            name,
            "c_api_shared_globals" | "c_api_global_links" | "c_api_table_links"
        ) {
            // The func.new draft has no encoder in wat.
            fs::copy(dir.join("module.wasm"), &binary).unwrap();
        } else {
            fs::write(&binary, wat::parse_file(input).unwrap()).unwrap();
        }
        assert!(Command::new(exe).arg(binary).status().unwrap().success());
    }
    if matches!(name, "c_api" | "c_api_imports") {
        let exe = tmp.0.join("allocations");
        assert!(
            Command::new("cc")
                .args([
                    "-std=c11",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-pedantic",
                    "-fuse-ld=mold",
                    "-Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=posix_memalign",
                    "-I",
                ])
                .arg(&dir)
                .arg(format!("tests/fixtures/{name}_alloc.c"))
                .arg(target.join("debug/libigata_c_api.a"))
                .args(["-ldl", "-lpthread", "-lm", "-o"])
                .arg(&exe)
                .status()
                .unwrap()
                .success()
        );
        assert!(Command::new(exe).status().unwrap().success());
    }
    let header = fs::read(dir.join("igata.h")).unwrap();
    igata::c_api::generate(input, &out).unwrap();
    assert_eq!(header, fs::read(dir.join("igata.h")).unwrap());
}

#[test]
fn packet_layout_accounts_for_resources_imports_private_targets_and_the_arity_limit() {
    let tmp = Temp::new("slots");
    let input = tmp.0.join("guest.wat");
    let out = tmp.0.join("out");
    let max = format!(
        "(module (func (export \"max\") (param {})))",
        "i32 ".repeat(64)
    );
    for (slots, source) in [
        (1, r#"(module (memory (export "memory") 1))"#),
        (
            3,
            r#"(module (import "m" "f" (func (param i32 i64 f32))) (func (export "unit")))"#,
        ),
        (
            5,
            r#"(module (func $f (param i32 i32 i32 i32 i32)) (table (export "table") funcref (elem $f)))"#,
        ),
        (64, max.as_str()),
    ] {
        fs::write(&input, source).unwrap();
        igata::c_api::generate(&input, &out).unwrap();
        let header = fs::read_to_string(out.join("capi/igata.h")).unwrap();
        let adapter = fs::read_to_string(out.join("capi/src/lib.rs")).unwrap();
        assert!(header.contains(&format!("#define IGATA_PACKET_SLOTS {slots}\n")));
        assert!(adapter.contains(&format!("const ABI_SLOTS:usize={slots};")));
    }
}

#[test]
fn invalid_body_leaves_header_and_guest_together() {
    let tmp = Temp::new("atomic");
    let input = tmp.0.join("module.wat");
    let out = tmp.0.join("guest");
    fs::write(
        &input,
        r#"(module (func (export "kept") (result i32) i32.const 7))"#,
    )
    .unwrap();
    igata::c_api::generate(&input, &out).unwrap();
    let paths = [
        "capi/igata.h",
        "capi/src/lib.rs",
        "src/lib.rs",
        "src/part0.rs",
    ];
    let read = || paths.map(|path| fs::read(out.join(path)).unwrap());
    let before = read();
    fs::write(
        &input,
        r#"(module (func (export "removed") (result i32) i32.add))"#,
    )
    .unwrap();
    assert!(igata::c_api::generate(&input, &out).is_err());
    assert_eq!(read(), before);
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
#[ignore = "paired release-build callback microbenchmark"]
fn callback_slot_dispatch_cost() {
    let tmp = Temp::new("dispatch");
    let input = tmp.0.join("bench.wat");
    let out = tmp.0.join("out");
    let mut module = String::from("(module");
    for slot in 0..=127 {
        module.push_str(&format!(
            r#"(import "bench" "f{slot}" (func (param i32) (result i32)))"#
        ));
    }
    for slot in [0, 127] {
        module.push_str(&format!(
            r#"(func (export "run{slot}") (param i32) (result i32) (local i32)
                 loop
                   local.get 1 call {slot} local.set 1
                   local.get 0 i32.const 1 i32.sub local.tee 0 br_if 0
                 end
                 local.get 1)"#
        ));
    }
    module.push(')');
    fs::write(&input, module).unwrap();
    igata::c_api::generate(&input, &out).unwrap();
    let dir = out.join("capi");
    let src = dir.join("src/lib.rs");
    let generated = fs::read_to_string(&src).unwrap();
    let baseline = generated.replace(
        "let slot = FUNCTION_SLOTS.get(id).map_or(id, |&i| i as usize);",
        "let slot = if _name.is_empty() { id } else { _name.parse::<usize>().unwrap() };",
    );
    assert_ne!(baseline, generated);
    for (name, source) in [("decimal", baseline), ("indexed", generated)] {
        fs::write(&src, source).unwrap();
        assert!(
            Command::new(env!("CARGO"))
                .args([
                    "build",
                    "--quiet",
                    "--offline",
                    "--release",
                    "--manifest-path"
                ])
                .arg(dir.join("Cargo.toml"))
                .env("CARGO_TARGET_DIR", dir.join("target"))
                .status()
                .unwrap()
                .success()
        );
        assert!(
            Command::new("cc")
                .args(["-O3", "-std=c11", "-fuse-ld=mold", "-I"])
                .arg(&dir)
                .arg("tests/fixtures/c_api_dispatch.c")
                .arg(dir.join("target/release/libigata_c_api.a"))
                .args(["-lm", "-lpthread", "-ldl", "-o"])
                .arg(tmp.0.join(name))
                .status()
                .unwrap()
                .success()
        );
    }
    let mut samples = [[Vec::new(), Vec::new()], [Vec::new(), Vec::new()]];
    for run in 0..9 {
        for i in [run % 2, 1 - run % 2] {
            let name = ["decimal", "indexed"][i];
            let result = Command::new(tmp.0.join(name)).output().unwrap();
            assert!(result.status.success());
            let values = String::from_utf8(result.stdout).unwrap();
            let mut lines = values.lines();
            for sample in &mut samples[i] {
                sample.push(lines.next().unwrap().parse::<f64>().unwrap());
            }
        }
    }
    for (name, pair) in ["decimal", "indexed"].into_iter().zip(samples) {
        for (slot, mut sample) in [0, 127].into_iter().zip(pair) {
            sample.sort_by(f64::total_cmp);
            println!(
                "callback {name} slot {slot} median {} ns {sample:?}",
                sample[4]
            );
        }
    }
}
