#![cfg(feature = "components")]

struct Scratch(std::path::PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "igata-component-{label}-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn validate_and_select_nested_core() {
    let tmp = Scratch::new("extract");
    let dir = &tmp.0;
    let src = dir.join("component.wat");
    std::fs::write(
        &src,
        r#"(component
        (core module (func (export "first")))
        (component (core module (func (export "second") (result i32) i32.const 2))))"#,
    )
    .unwrap();
    let output = dir.join("selected");
    let select = |index| {
        igata::generate(
            &src,
            &output,
            &igata::Options {
                extract_core: Some(index),
                ..Default::default()
            },
        )
    };
    assert!(select(2).is_err());
    select(1).unwrap();
    let code = std::fs::read_to_string(output.join("src/lib.rs")).unwrap();
    assert!(code.contains("export_second") && !code.contains("export_first"));
}

#[test]
fn linked_instances_and_canonical_values() {
    run_fixture("component", include_str!("fixtures/component.in"));
}

#[test]
fn preview2_explicit_insecure_seed_is_independent_of_random() {
    run_fixture("preview2-seed", include_str!("fixtures/preview2-seed.in"));
}

#[test]
fn preview2_initial_cwd_is_absent_in_the_guest_abi() {
    let scratch = Scratch::new("initial-cwd-input");
    let input = scratch.0.join("initial-cwd.wat");
    std::fs::write(
        &input,
        r#"(component
          (import "wasi:cli/environment@0.2.3" (instance $env
            (export "initial-cwd" (func (result (option string))))))
          (alias export $env "initial-cwd" (func $cwd))
          (core module $heap
            (memory (export "mem") 1)
            ;; An absent option must not allocate a string payload.
            (func (export "realloc") (param i32 i32 i32 i32) (result i32)
              unreachable))
          (core instance $heap (instantiate $heap))
          (alias core export $heap "mem" (core memory $mem))
          (alias core export $heap "realloc" (core func $alloc))
          (core func $get (canon lower (func $cwd) (memory $mem) (realloc $alloc)))
          (core instance $imports (export "mem" (memory $mem)) (export "get" (func $get)))
          (core module $guest
            (import "env" "mem" (memory 1))
            (import "env" "get" (func $get (param i32)))
            ;; The memory32 option<string> occupies [16,28): tag at 16,
            ;; then an aligned pointer/length payload only for the Some arm.
            (data (i32.const 15) "\a1")
            (data (i32.const 28) "\b2")
            (func (export "capture")
              i32.const 16 i32.const 127 i32.store8
              i32.const 16 call $get)
            (func (export "saved") (result i32) i32.const 16)
            (func (export "tag") (result i32) i32.const 16 i32.load8_u)
            (func (export "guards") (result i32)
              i32.const 15 i32.load8_u i32.const 161 i32.eq
              i32.const 28 i32.load8_u i32.const 178 i32.eq i32.and))
          (core instance $g (instantiate $guest (with "env" (instance $imports))))
          (func (export "capture") (canon lift (core func $g "capture")))
          (func (export "saved") (result (option string))
            (canon lift (core func $g "saved") (memory $mem)))
          (func (export "tag") (result u32) (canon lift (core func $g "tag")))
          (func (export "guards") (result bool) (canon lift (core func $g "guards"))))"#,
    )
    .unwrap();
    run_input(
        "initial-cwd-abi",
        &input,
        r#"
        use igata_guest::{component::Preview2, ComponentValue as V, Host, Instance, Limits, Trap};

        #[derive(Default)]
        struct Traced {
            wasi: Preview2,
            calls: Vec<(String, String, usize)>,
        }
        impl Host for Traced {
            fn call(&mut self, _: &str, _: &str, _: &[u64], _: &mut [u8]) -> Result<Vec<u64>, Trap> {
                Err(Trap::UnknownImport)
            }
            fn canonical(&mut self, iface: &str, method: &str, args: &[V]) -> Result<Option<V>, Trap> {
                self.calls.push((iface.into(), method.into(), args.len()));
                self.wasi.canonical(iface, method, args)
            }
        }

        fn main() {
            for populated in [false, true] {
                let mut host = Traced::default();
                if populated {
                    host.wasi.args.push("guest".into());
                    host.wasi.env.push(("PWD".into(), "/guest/not-a-cwd".into()));
                    host.wasi.mount("cwd-marker", vec![42]).unwrap();
                }
                let mut vm = Instance::new(host, Limits::default()).unwrap();
                assert!(vm.host.calls.is_empty());
                for _ in 0..2 {
                    assert_eq!(vm.invoke_component("capture", &[]), Ok(None));
                    assert_eq!(vm.invoke_component("tag", &[]), Ok(Some(V::Unsigned(0))));
                    assert_eq!(vm.invoke_component("saved", &[]), Ok(Some(V::Case(0, None))));
                    assert_eq!(vm.invoke_component("guards", &[]), Ok(Some(V::Bool(true))));
                }
                // Do not read or constrain padding or the inactive string arm.
                assert_eq!(
                    vm.host.calls,
                    vec![
                        ("wasi:cli/environment@0.2.3".to_owned(), "initial-cwd".to_owned(), 0);
                        2
                    ]
                );
            }
        }
        "#,
    );
}

#[test]
fn preview2_monotonic_clock_preserves_the_full_scalar_abi() {
    let scratch = Scratch::new("monotonic-clock-input");
    let input = scratch.0.join("clock.wat");
    std::fs::write(
        &input,
        r#"(component
          (import "wasi:clocks/monotonic-clock@0.2.3" (instance $clock
            (export "now" (func (result u64)))
            (export "resolution" (func (result u64)))))
          (alias export $clock "now" (func $now))
          (alias export $clock "resolution" (func $resolution))
          (core func $now (canon lower (func $now)))
          (core func $resolution (canon lower (func $resolution)))
          (core instance $env
            (export "now" (func $now))
            (export "resolution" (func $resolution)))
          (core module $guest
            (import "env" "now" (func $now (result i64)))
            (import "env" "resolution" (func $resolution (result i64)))
            (func (export "sample") (result i64) call $now)
            (func (export "precision") (result i64) call $resolution))
          (core instance $g (instantiate $guest (with "env" (instance $env))))
          (func (export "sample") (result u64) (canon lift (core func $g "sample")))
          (func (export "precision") (result u64) (canon lift (core func $g "precision"))))"#,
    )
    .unwrap();
    run_input(
        "monotonic-clock-abi",
        &input,
        r#"
        use igata_guest::{component::Preview2, ComponentValue as V, Instance, Limits, Trap};
        use std::cell::Cell;

        thread_local! {
            static SAMPLE: Cell<u64> = const { Cell::new(0) };
            static CALLS: Cell<usize> = const { Cell::new(0) };
        }

        fn main() {
            // Both operations require an explicit clock. No real clock is
            // consulted; separate fresh instances avoid post-trap recovery.
            for name in ["sample", "precision"] {
                let mut vm = Instance::new(Preview2::default(), Limits::default()).unwrap();
                assert_eq!(vm.invoke_component(name, &[]), Err(Trap::UnknownImport));
            }

            let mut host = Preview2::default();
            host.clock = Some(|wall| {
                assert!(!wall, "monotonic clock requested the wall clock");
                CALLS.set(CALLS.get() + 1);
                SAMPLE.get()
            });
            CALLS.set(0);
            let mut vm = Instance::new(host, Limits::default()).unwrap();
            assert_eq!(CALLS.get(), 0, "initialization sampled the host");
            assert_eq!(vm.invoke_component("precision", &[]), Ok(Some(V::Unsigned(1))));
            assert_eq!(CALLS.get(), 0, "resolution sampled the host");
            // The mock supplies a non-decreasing sequence, including equal
            // readings and both signs of the raw i64 ABI carrier.
            let readings = [
                0, 1, 1, u32::MAX as u64, 1u64 << 32,
                (1u64 << 63) - 1, 1u64 << 63, u64::MAX, u64::MAX,
            ];
            for (index, value) in readings.into_iter().enumerate() {
                SAMPLE.set(value);
                assert_eq!(vm.invoke_component("sample", &[]), Ok(Some(V::Unsigned(value))));
                assert_eq!(CALLS.get(), index + 1, "now must sample exactly once");
                assert_eq!(vm.invoke_component("precision", &[]), Ok(Some(V::Unsigned(1))));
                assert_eq!(CALLS.get(), index + 1, "resolution sampled the host");
            }
            assert_eq!(CALLS.get(), 9);
        }
        "#,
    );
}

#[test]
fn preview2_wall_clock_writes_the_guest_datetime_record() {
    let scratch = Scratch::new("wall-clock-input");
    let input = scratch.0.join("clock.wat");
    std::fs::write(
        &input,
        r#"(component
          (type $clock (instance
            (type (record (field "seconds" u64) (field "nanoseconds" u32)))
            (export "datetime" (type (eq 0)))
            (type (func (result 1)))
            (export "now" (func (type 2)))
            (export "resolution" (func (type 2)))))
          (import "wasi:clocks/wall-clock@0.2.3" (instance $clock (type $clock)))
          (alias export $clock "now" (func $now))
          (alias export $clock "resolution" (func $resolution))
          (core module $heap (memory (export "mem") 1))
          (core instance $heap (instantiate $heap))
          (alias core export $heap "mem" (core memory $mem))
          (core func $now (canon lower (func $now) (memory $mem)))
          (core func $resolution (canon lower (func $resolution) (memory $mem)))
          (core instance $env (export "mem" (memory $mem))
            (export "now" (func $now)) (export "resolution" (func $resolution)))
          (core module $guest
            (import "env" "mem" (memory 1))
            (import "env" "now" (func $now (param i32)))
            (import "env" "resolution" (func $resolution (param i32)))
            ;; The aligned record occupies [16, 32). Do not assert anything about padding.
            (data (i32.const 15) "\a1")
            (data (i32.const 32) "\b2")
            (func (export "sample") i32.const 16 call $now)
            (func (export "precision") i32.const 16 call $resolution)
            (func (export "seconds") (result i64) i32.const 16 i64.load)
            (func (export "nanos") (result i32) i32.const 24 i32.load)
            (func (export "guards") (result i32)
              i32.const 15 i32.load8_u i32.const 161 i32.eq
              i32.const 32 i32.load8_u i32.const 178 i32.eq i32.and))
          (core instance $g (instantiate $guest (with "env" (instance $env))))
          (func (export "sample") (canon lift (core func $g "sample")))
          (func (export "precision") (canon lift (core func $g "precision")))
          (func (export "seconds") (result u64) (canon lift (core func $g "seconds")))
          (func (export "nanos") (result u32) (canon lift (core func $g "nanos")))
          (func (export "guards") (result bool) (canon lift (core func $g "guards"))))"#,
    )
    .unwrap();
    run_input(
        "wall-clock-abi",
        &input,
        r#"
        use igata_guest::{component::Preview2, ComponentValue as V, Instance, Limits, Trap};
        use std::cell::Cell;

        thread_local! { static CALLS: Cell<u32> = const { Cell::new(0) }; }

        fn main() {
            // Use fresh instances: a failed import may lock a component store.
            for name in ["sample", "precision"] {
                let mut vm = Instance::new(Preview2::default(), Limits::default()).unwrap();
                assert_eq!(vm.invoke_component(name, &[]), Err(Trap::UnknownImport));
            }
            let mut host = Preview2::default();
            host.clock = Some(|wall| {
                assert!(wall);
                CALLS.set(CALLS.get() + 1);
                u64::MAX
            });
            let mut vm = Instance::new(host, Limits::default()).unwrap();
            for (name, seconds, nanos) in [
                ("sample", 18_446_744_073, 709_551_615),
                ("precision", 0, 1),
            ] {
                assert_eq!(vm.invoke_component(name, &[]), Ok(None));
                assert_eq!(vm.invoke_component("seconds", &[]), Ok(Some(V::Unsigned(seconds))));
                assert_eq!(vm.invoke_component("nanos", &[]), Ok(Some(V::Unsigned(nanos))));
                assert_eq!(vm.invoke_component("guards", &[]), Ok(Some(V::Bool(true))));
                assert_eq!(CALLS.get(), 1);
            }
        }
        "#,
    );
}

#[test]
fn preview2_random_bytes_lower_a_guest_owned_list() {
    let scratch = Scratch::new("random-bytes-input");
    let input = scratch.0.join("random.wat");
    std::fs::write(
        &input,
        r#"(component
          (import "wasi:random/random@0.2.3" (instance $random
            (export "get-random-bytes" (func (param "len" u64) (result (list u8))))))
          (alias export $random "get-random-bytes" (func $bytes))
          (core module $heap
            (memory (export "mem") 1)
            (global $allocations (mut i32) (i32.const 0))
            (func (export "allocations") (result i32) global.get $allocations)
            ;; One fresh test instance per request; only byte-aligned, small
            ;; nonempty allocations are admitted to this private buffer.
            (func (export "realloc") (param i32 i32 i32 i32) (result i32)
              local.get 0 local.get 1 i32.or if unreachable end
              local.get 2 i32.const 1 i32.ne if unreachable end
              local.get 3 i32.eqz if unreachable end
              local.get 3 i32.const 17 i32.gt_u if unreachable end
              global.get $allocations if unreachable end
              i32.const 1 global.set $allocations
              i32.const 256))
          (core instance $heap (instantiate $heap))
          (alias core export $heap "mem" (core memory $mem))
          (alias core export $heap "realloc" (core func $alloc))
          (core func $get (canon lower (func $bytes) (memory $mem) (realloc $alloc)))
          (core instance $env (export "mem" (memory $mem)) (export "get" (func $get)))
          (core module $guest
            (import "env" "mem" (memory 1))
            (import "env" "get" (func $get (param i64 i32)))
            ;; The list descriptor is two memory32 words at [16,24).
            (data (i32.const 15) "\a1")
            (data (i32.const 24) "\b2")
            ;; A guard before the payload and sentinel bytes throughout its
            ;; maximum span, including the byte after a 17-byte payload.
            (data (i32.const 255) "\cc\cc\cc\cc\cc\cc\cc\cc\cc\cc\cc\cc\cc\cc\cc\cc\cc\cc\cc")
            (func (export "capture") (param i64)
              local.get 0 i32.const 16 call $get)
            (func (export "saved") (result i32) i32.const 16)
            (func (export "pointer") (result i32) i32.const 16 i32.load)
            (func (export "length") (result i32) i32.const 20 i32.load)
            (func (export "guards") (param i32) (result i32)
              i32.const 15 i32.load8_u i32.const 161 i32.eq
              i32.const 24 i32.load8_u i32.const 178 i32.eq i32.and
              i32.const 255 i32.load8_u i32.const 204 i32.eq i32.and
              i32.const 256 local.get 0 i32.add i32.load8_u i32.const 204 i32.eq i32.and))
          (core instance $g (instantiate $guest (with "env" (instance $env))))
          (func (export "capture") (param "len" u64) (canon lift (core func $g "capture")))
          (func (export "saved") (result (list u8))
            (canon lift (core func $g "saved") (memory $mem)))
          (func (export "pointer") (result u32) (canon lift (core func $g "pointer")))
          (func (export "length") (result u32) (canon lift (core func $g "length")))
          (func (export "allocations") (result u32) (canon lift (core func $heap "allocations")))
          (func (export "guards") (param "len" u32) (result bool)
            (canon lift (core func $g "guards"))))"#,
    )
    .unwrap();
    run_input(
        "random-bytes-abi",
        &input,
        r#"
        use igata_guest::{component::Preview2, ComponentValue as V, Instance, Limits, Trap};
        use std::cell::Cell;

        thread_local! {
            static CALLS: Cell<usize> = const { Cell::new(0) };
            static LAST_LEN: Cell<usize> = const { Cell::new(0) };
        }

        fn main() {
            // Missing provider is denied even for an empty request.
            for n in [0, 9] {
                let mut vm = Instance::new(Preview2::default(), Limits::default()).unwrap();
                assert_eq!(vm.invoke_component("capture", &[V::Unsigned(n)]), Err(Trap::UnknownImport));
            }

            // A deterministic test-only provider, never ambient entropy.
            for n in [0, 1, 7, 8, 9, 17] {
                CALLS.set(0);
                LAST_LEN.set(usize::MAX);
                let mut host = Preview2::default();
                host.random = Some(|bytes| {
                    CALLS.set(CALLS.get() + 1);
                    LAST_LEN.set(bytes.len());
                    for (i, byte) in bytes.iter_mut().enumerate() {
                        *byte = ((29 * i + 11) & 255) as u8;
                    }
                    true
                });
                let mut vm = Instance::new(host, Limits::default()).unwrap();
                let expected = (0..n).map(|i| ((29 * i + 11) & 255) as u8).collect();
                assert_eq!(vm.invoke_component("capture", &[V::Unsigned(n)]), Ok(None));
                assert_eq!(vm.invoke_component("length", &[]), Ok(Some(V::Unsigned(n))));
                assert_eq!(vm.invoke_component("allocations", &[]), Ok(Some(V::Unsigned(u64::from(n != 0)))));
                if n != 0 {
                    assert_eq!(vm.invoke_component("pointer", &[]), Ok(Some(V::Unsigned(256))));
                }
                assert_eq!(vm.invoke_component("saved", &[]), Ok(Some(V::Bytes(expected))));
                assert_eq!(vm.invoke_component("guards", &[V::Unsigned(n)]), Ok(Some(V::Bool(true))));
                assert_eq!(CALLS.get(), 1);
                assert_eq!(LAST_LEN.get(), n as usize);
            }

            CALLS.set(0);
            let mut host = Preview2::default();
            host.random = Some(|bytes| {
                CALLS.set(CALLS.get() + 1);
                bytes.fill(0xa5);
                false
            });
            let mut vm = Instance::new(host, Limits::default()).unwrap();
            assert_eq!(vm.invoke_component("capture", &[V::Unsigned(7)]), Err(Trap::UnknownImport));
            assert_eq!(CALLS.get(), 1);

            // The built-in host rejects this size before allocation or callback.
            let mut host = Preview2::default();
            host.random = Some(|_| panic!("over-limit random request reached provider"));
            let mut vm = Instance::new(host, Limits::default()).unwrap();
            assert_eq!(
                vm.invoke_component("capture", &[V::Unsigned((16 << 20) + 1)]),
                Err(Trap::ResourceLimitExceeded)
            );
        }
        "#,
    );
}

#[test]
fn component_cli_lifts_string() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_igata"))
        .args(["component", "tests/guests/component.wat", "utf16", "aπ𐐀"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, "aπ𐐀\n".as_bytes());
}

#[cfg(feature = "wit")]
#[test]
fn decode_wit_signatures() {
    let file = std::path::Path::new("tests/guests/component.wat");
    let world = igata::component::wit(file).unwrap();
    assert!(
        world.contains("import double: func(value: u32) -> u32;"),
        "{world}"
    );
    assert!(
        world.contains("export utf8: func(text: string) -> string;"),
        "{world}"
    );
    assert!(world.contains("list<u8>"));
    let async_world =
        igata::component::wit(std::path::Path::new("tests/guests/async.wat")).unwrap();
    for text in [
        "import compute: async func",
        "export fetch-text: async func",
        "list<u32, 5>",
        "stream<u32>",
        "future<u32>",
        "map<u32, u32>",
    ] {
        assert!(async_world.contains(text), "{async_world}");
    }
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_igata"))
        .arg("wit")
        .arg(file)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, world.as_bytes());
    assert!(igata::component::wit(std::path::Path::new("tests/guests/control.wat")).is_err());
    let tmp = Scratch::new("wit-type-exports");
    let file = tmp.0.join("mixed.wat");
    std::fs::write(
        &file,
        r#"(component
          (import "base" (type $b (sub resource)))
          (type $r (resource (rep i32)))
          (export $t "item" (type $r))
          (core module $m (func (export "run") (param i32 i32)) (func (export "plain")))
          (core instance $m (instantiate $m))
          (func $plain (canon lift (core func $m "plain")))
          (export $published "bindings" (func $plain))
          (core func (canon lower (func $published)))
          (func (export "borrow-both") (param "lhs" (borrow $b)) (param "rhs" (borrow $t)) (canon lift (core func $m "run"))))"#,
    )
    .unwrap();
    let mixed = igata::component::wit(&file).unwrap();
    assert!(mixed.contains("export bindings: func();"), "{mixed}");
    assert!(mixed.contains("export bindings1: interface"), "{mixed}");
    assert_eq!(mixed.matches("use imported-types.{base};").count(), 2);
    wit_parser::Resolve::default()
        .push_source("mixed.wit", &mixed)
        .unwrap();
    for (fixture, expected) in [
        ("resource", "export leak: func(handle: borrow<external>);"),
        (
            "resource64",
            "read-async: async func(r: borrow<number>) -> u64;",
        ),
        ("gc-object", "read: async func(v: borrow<item>) -> u32;"),
        (
            "gc-future-bits",
            "send-large: func(value: u32) -> future<large>;",
        ),
    ] {
        let file = std::path::Path::new("tests/guests").join(format!("{fixture}.wat"));
        let world = igata::component::wit(&file).unwrap();
        assert!(world.contains(expected), "{world}");
        wit_parser::Resolve::default()
            .push_source("bindings.wit", &world)
            .unwrap();
    }
}

#[test]
fn guest_resources_and_reentrant_destructor() {
    run_fixture("resource", include_str!("fixtures/resource.in"));
}

#[test]
fn nested_components_share_bindings_and_isolate_state() {
    run_fixture("nested", include_str!("fixtures/nested.in"));
}

#[test]
fn inherited_preview2_arguments_are_captured_in_separate_child_memories() {
    run_fixture(
        "preview2-env-children",
        include_str!("fixtures/preview2-env-children.in"),
    );
}

#[test]
fn resource_ownership_across_components() {
    run_fixture("ownership", include_str!("fixtures/ownership.in"));
}

#[test]
fn channels_between_components() {
    run_fixture("pipeline", include_str!("fixtures/pipeline.in"));
}

#[test]
fn async_component_tasks_and_channels() {
    run_fixture("async", include_str!("fixtures/async.in"));
}

fn run_fixture(name: &str, driver: &str) {
    let path = format!("tests/guests/{name}.wat");
    run_input(name, std::path::Path::new(&path), driver);
}

fn run_input(name: &str, input: &std::path::Path, driver: &str) {
    run_profile(name, input, driver, "full");
}

fn run_profile(name: &str, input: &std::path::Path, driver: &str, profile: &str) {
    use std::{fs, process::Command};
    let tmp = Scratch::new(name);
    let dir = &tmp.0;
    igata::generate(
        input,
        dir,
        &igata::Options {
            split_crates: if name == "resource" { 1 } else { 3 },
            wasm_profile: profile.into(),
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(dir.join("src/main.rs"), driver).unwrap();
    let mut guest = Command::new(env!("CARGO"));
    guest
        .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
        .arg(dir.join("Cargo.toml"));
    assert!(guest.status().unwrap().success());
    if name == "async" {
        assert!(
            guest
                .env("CARGO_PROFILE_DEV_PANIC", "abort")
                .args(["--", "cleanup-only"])
                .status()
                .unwrap()
                .success(),
            "async cleanup failed with panic=abort"
        );
    }
}

#[test]
fn reject_component_expansion_before_emitting_rust() {
    use std::{fs, process::Command};
    let tmp = Scratch::new("graph-limit");
    let dir = &tmp.0;
    let input = dir.join("graph.wat");
    let output = dir.join("guest");
    for (depth, copies) in [(26, 1), (12, 2)] {
        let mut body = String::new();
        for _ in 0..depth {
            body = format!(
                "(component {body}){}",
                "(instance (instantiate 0))".repeat(copies)
            );
        }
        fs::write(&input, format!("(component {body})")).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_igata"))
            .arg("compile")
            .arg(&input)
            .arg("-o")
            .arg(&output)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success() && stderr.contains("component graph exceeds limits"),
            "{stderr}"
        );
        assert!(!output.join("src/lib.rs").exists());
    }
}

#[test]
fn reject_colliding_public_interface_versions() {
    let tmp = Scratch::new("version-collision");
    let input = tmp.0.join("collision.wat");
    std::fs::write(
        &input,
        r#"(component
          (import "first" (instance $a (export "left" (func))))
          (import "second" (instance $b (export "right" (func))))
          (export "demo:pkg/api@1" (version-suffix ".2.3") (instance $a))
          (export "demo:pkg/api@1.2.3" (instance $b)))"#,
    )
    .unwrap();
    let out = tmp.0.join("out");
    let err = igata::generate(&input, &out, &Default::default()).unwrap_err();
    assert!(err.contains("ambiguous public interface"), "{err}");
    assert!(!out.join("src/lib.rs").exists());
}

#[test]
fn reject_colliding_host_interface_versions() {
    let cases = [
        (
            "root-host-version-collision",
            r#"(component
              (import "demo:pkg/api@1" (version-suffix ".2.3") (instance $first
                (export "left" (func))))
              (import "demo:pkg/api@1.2.3" (instance
                (export "right" (func))))
              (export "first" (instance $first)))"#,
            "ambiguous host interface",
        ),
        (
            "nested-host-version-collision",
            r#"(component
              (import "settings" (instance $settings
                (export "demo:pkg/api@1" (version-suffix ".2.3") (instance
                  (export "left" (func))))
                (export "demo:pkg/api@1.2.3" (instance
                  (export "right" (func))))))
              (export "config" (instance $settings)))"#,
            "ambiguous nested host interface",
        ),
    ];
    for (name, source, diagnostic) in cases {
        let tmp = Scratch::new(name);
        let input = tmp.0.join("collision.wat");
        std::fs::write(&input, source).unwrap();
        let out = tmp.0.join("out");
        let err = igata::generate(&input, &out, &Default::default()).unwrap_err();
        assert!(err.contains(diagnostic), "{name}: {err}");
        assert!(!out.join("src/lib.rs").exists());
    }
}

#[test]
fn component_start_order_and_traps() {
    run_fixture("reexport", include_str!("fixtures/reexport.in"));
    run_fixture("root-values", include_str!("fixtures/root-values.in"));
    run_fixture("start", include_str!("fixtures/start.in"));
    run_fixture("async-start", include_str!("fixtures/async-start.in"));
}

#[test]
fn cooperative_component_threads() {
    run_fixture("cooperative", include_str!("fixtures/cooperative.in"));
}

#[test]
fn spawn_modes_validate_signatures_before_instantiation() {
    let tmp = Scratch::new("spawn-modes");
    let src = tmp.0.join("mode.wat");
    for (i, (ty, mode, valid)) in [
        ("(func (param i64))", "", true),
        ("(shared (func (param i32)))", "", true),
        ("(shared (func (param i64)))", "shared", true),
        ("(func (param i32))", "shared", false),
        ("(shared (func (param f32)))", "shared", false),
        ("(shared (func (param i64) (result i32)))", "", false),
    ]
    .into_iter()
    .enumerate()
    {
        let text = format!(
            r#"(component (core type $ty {ty})
              (component $unused
                (alias outer 1 $ty (core type $entry))
                (core func $spawn (canon thread.spawn-ref {mode} $entry))))"#
        );
        std::fs::write(&src, text).unwrap();
        let result = igata::generate(&src, &tmp.0.join(i.to_string()), &Default::default());
        assert_eq!(result.is_ok(), valid, "case {i}: {:?}", result.err());
    }
}

#[test]
fn component_traps_lock_the_store_until_reinstantiation() {
    run_fixture("lockdown", include_str!("fixtures/lockdown.in"));
}

#[test]
fn synchronous_abi_blocks_on_async_component_types() {
    run_fixture("mixed-async", include_str!("fixtures/mixed-async.in"));
}

#[test]
fn static_exports_keep_lexical_scopes_and_fresh_instances() {
    run_fixture("static-exports", include_str!("fixtures/static-exports.in"));
}

#[test]
fn task_return_checks_structural_result_identity() {
    run_fixture("task-result", include_str!("fixtures/task-result.in"));
}

#[test]
fn canonical_adapters_isolate_thread_storage() {
    run_fixture(
        "adapter-context",
        include_str!("fixtures/adapter-context.in"),
    );
}

#[test]
fn direct_gc_tail_calls_resume_with_all_results() {
    run_fixture("gc-direct-poll", include_str!("fixtures/gc-direct-poll.in"));
}

#[test]
fn direct_lifts_without_a_core_module() {
    run_fixture("direct-lifts", include_str!("fixtures/direct-lifts.in"));
}

#[test]
fn bounded_parallel_component_agents() {
    run_fixture("agents", include_str!("fixtures/agents.in"));
}

#[test]
fn channel_payloads_move_nested_handles() {
    run_fixture("payloads", include_str!("fixtures/payloads.in"));
}

#[test]
fn nested_async_calls_resume_across_invocations() {
    run_fixture("gc-queued", include_str!("fixtures/gc-queued.in"));
    run_fixture("deferred", include_str!("fixtures/deferred.in"));
}

#[test]
fn canonical_memory64_and_mixed_channel_widths() {
    run_fixture("canonical64", include_str!("fixtures/canonical64.in"));
}

#[test]
fn gc_canonical_scalars_use_direct_core_signatures() {
    run_fixture("canonical-gc", include_str!("fixtures/canonical-gc.in"));
}

#[test]
fn reject_invalid_or_unsupported_gc_bindings_before_emission() {
    let tmp = Scratch::new("gc-bindings");
    let input = tmp.0.join("component.wat");
    let output = tmp.0.join("guest");
    for (source, message) in [
        (
            r#"(component
                (core module $m (func (export "s") (param arrayref)))
                (core instance $i (instantiate $m))
                (func (export "s") (param "s" string) (canon lift (core func $i "s") gc)))"#,
            "unsupported GC canonical layout",
        ),
        (
            r#"(component
                (core module $m (func (export "s") (param arrayref)))
                (core instance $i (instantiate $m))
                (func (export "s") (param "s" string) (canon lift (core func $i "s") gc string-encoding=latin1+utf16))
                (core module $bad (func (result f32) i32.const 1)))"#,
            "type mismatch: expected f32, found i32",
        ),
        (
            r#"(component
                (core module $m (type $bytes (array i8)) (func (export "s") (param (ref null $bytes))))
                (core instance $i (instantiate $m))
                (func (export "s") (param "s" (map u32 u8)) (canon lift (core func $i "s") gc)))"#,
            "expected to lower component `tuple`",
        ),
        (
            r#"(component
                (core module $m (func (export "s") (param arrayref)))
                (core instance $i (instantiate $m))
                (func (export "s") (param "s" string) (canon lift (core func $i "s") gc string-encoding=latin1+utf16))
                (type $bad (map f32 u8)))"#,
            "invalid map key type",
        ),
        (
            r#"(component
                (import "f" (func $f (param "n" u32)))
                (core func (canon lower (func $f) gc gc)))"#,
            "duplicate GC builtin option",
        ),
        (
            r#"(component
                (core module $m
                  (type $bytes (struct))
                  (func (export "s") (param (ref null $bytes)) local.get 0 drop))
                (core instance $i (instantiate $m))
                (func (export "s") (param "s" (option u32)) (canon lift (core func $i "s") gc)))"#,
            "unsupported GC canonical layout",
        ),
        (
            r#"(component
                (core module $m
                  (rec
                    (type $base (sub (struct)))
                    (type $none (sub final $base (struct)))
                    (type $some (sub final $base (struct (field f64)))))
                  (func (export "s") (param (ref null $base))))
                (core instance $i (instantiate $m))
                (func (export "s") (param "s" (option u32)) (canon lift (core func $i "s") gc)))"#,
            "unsupported GC canonical layout",
        ),
        (
            r#"(component
                (core module $m
                  (type $bytes (array i16))
                  (func (export "s") (param (ref null $bytes))))
                (core instance $i (instantiate $m))
                (func (export "s") (param "s" string)
                  (canon lift (core func $i "s") gc string-encoding=latin1+utf16)))"#,
            "expected to lower component `string`",
        ),
        (
            r#"(component
                (core module $m (func (export "s") (param (ref null struct))))
                (core instance $i (instantiate $m))
                (func (export "s") (param "s" string)
                  (canon lift (core func $i "s") gc string-encoding=latin1+utf16)))"#,
            "expected to lower component `string`",
        ),
        (
            r#"(component
                (core module $m
                  (func (export "cb") (param i32 i32 i32) (result i32) i32.const 0)
                  (func (export "s") (result i64) i64.const 1))
                (core instance $i (instantiate $m))
                (alias core export $i "cb" (core func $cb))
                (func (export "s") async (result u64)
                  (canon lift (core func $i "s") async gc (callback $cb))))"#,
            "GC callback requires a single i32 control result",
        ),
    ] {
        std::fs::write(&input, source).unwrap();
        let result = std::process::Command::new(env!("CARGO_BIN_EXE_igata"))
            .arg("compile")
            .arg(&input)
            .arg("-o")
            .arg(&output)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "{stderr}");
        assert!(stderr.contains(message), "{stderr}");
        assert!(!output.join("src/lib.rs").exists());
    }
}

#[test]
fn gc_canonical_references_and_async_host() {
    run_fixture("gc-refs", include_str!("fixtures/gc-refs.in"));
}

#[test]
fn gc_sum_cases_use_checked_recursion_groups() {
    run_fixture("gc-cases", include_str!("fixtures/gc-cases.in"));
    let tmp = Scratch::new("gc-tagged-shape");
    let input = tmp.0.join("bad.wat");
    for (tag, payload, base) in [
        ("i16", "i32", "$base"),
        ("(mut i8)", "i32", "$base"),
        ("i8", "(mut i32)", "$base"),
        ("i8", "i32", "(exact $base)"),
    ] {
        std::fs::write(
            &input,
            format!(
                r#"(component
          (core module $m
            (rec
              (type $base (sub (struct (field {tag}))))
              (type $none (sub final $base (struct (field {tag}))))
              (type $some (sub final $base (struct (field {tag} {payload})))))
            (func (export "run") (param (ref {base}))))
          (core instance $m (instantiate $m))
          (func (param "v" (option u32)) (canon lift (core func $m "run") gc)))"#
            ),
        )
        .unwrap();
        let err = igata::generate(&input, &tmp.0.join("bad"), &Default::default()).unwrap_err();
        assert!(err.contains("GC canonical layout"), "{err}");
    }
}

#[test]
fn gc_shared_arrays_and_nested_structs() {
    run_fixture("gc-shared", include_str!("fixtures/gc-shared.in"));
}

#[test]
fn task_resolution_enforces_borrow_scope_immediately() {
    run_fixture("borrow-scope", include_str!("fixtures/borrow-scope.in"));
}

#[test]
fn gc_nested_maps_and_async_lowering() {
    run_fixture("gc-maps", include_str!("fixtures/gc-maps.in"));
    #[cfg(feature = "wit")]
    {
        let world =
            igata::component::wit(std::path::Path::new("tests/guests/gc-maps.wat")).unwrap();
        for signature in [
            "import change: async func(v: map<string, map<u32, u8>>)",
            "export id: func(x: map<u32, u8>) -> map<u32, u8>",
            "export pairs: func(x: list<tuple<u32, u8>>)",
            "export fixed: func(x: list<tuple<u32, u8>, 1>)",
        ] {
            assert!(world.contains(signature), "{world}");
        }
    }
}

#[test]
fn gc_compact_string_uses_concrete_width_at_runtime() {
    run_fixture("gc-compact", include_str!("fixtures/gc-compact.in"));
}

#[test]
fn gc_outer_map_alias_uses_compact_text_without_concrete_array_declarations() {
    run_fixture("gc-map-compact", include_str!("fixtures/gc-map-compact.in"));
    #[cfg(feature = "wit")]
    {
        let world =
            igata::component::wit(std::path::Path::new("tests/guests/gc-map-compact.wat")).unwrap();
        assert!(
            world.contains("func(x: map<string, string>) -> map<string, string>"),
            "{world}"
        );
    }
}

#[test]
fn gc_channel_buffers_survive_collection() {
    run_fixture("gc-channel", include_str!("fixtures/gc-channel.in"));
}

#[test]
fn inferred_gc_tuple_parameters_at_the_flat_limits() {
    let tmp = Scratch::new("gc-width");
    let src = tmp.0.join("case.wat");
    for (mode, limit, result) in [("", 16, ""), ("async", 4, "(result i32)")] {
        for width in [limit, limit + 1, 256] {
            let tuple = "u32 ".repeat(width);
            let fields = "i32 ".repeat(width);
            let params = if width > limit {
                "(ref $args)"
            } else {
                &fields
            };
            let wat = format!(
                r#"(component
                  (import "accept" (func $accept {mode} (param "numbers" (tuple {tuple}))))
                  (core func $accept (canon lower (func $accept) {mode} gc))
                  (core module $m
                    (type $tuple (struct (field {fields})))
                    (type $args (struct (field (ref $tuple))))
                    (import "" "accept" (func (param {params}) {result})))
                  (core instance (instantiate $m (with "" (instance
                    (export "accept" (func $accept)))))))"#
            );
            std::fs::write(&src, wat).unwrap();
            let out = tmp.0.join(format!("width-{limit}-{width}"));
            igata::generate(&src, &out, &Default::default()).unwrap();
        }
    }
}

#[test]
fn live_host_stream_and_future_inputs() {
    run_fixture("live-input", include_str!("fixtures/live-input.in"));
}

#[test]
fn mixed_streams_copy_both_directions_with_nonzero_offsets() {
    run_fixture(
        "gc-mixed-stream",
        include_str!("fixtures/gc-mixed-stream.in"),
    );
}

#[test]
fn gc_channel_rejects_invalid_builtin_types_and_options() {
    let tmp = Scratch::new("gc-channel-invalid");
    let input = tmp.0.join("bad.wat");
    let output = tmp.0.join("bad");
    let module = include_str!("guests/gc-channel.wat");
    for (from, to) in [
        ("(array (mut i8))", "(array i8)"),
        ("(field (mut (ref null $wide)))", "(field (ref null $wide))"),
        ("(stream u8)", "(stream u16)"),
        ("(future string)", "(future f64)"),
        ("error-context.new gc", "error-context.new async gc"),
        (
            "stream.write $st async gc",
            "stream.write $st async async gc",
        ),
        ("stream.read $st async gc", "stream.read $ft async gc"),
    ] {
        std::fs::write(&input, module.replace(from, to)).unwrap();
        let result = igata::generate(&input, &output, &igata::Options::default());
        assert!(result.is_err(), "accepted {to}");
        assert!(!output.join("src/lib.rs").exists());
    }
}

#[test]
fn packed_gc_subtasks_trace_results_and_cancel() {
    run_fixture("gc-subtask", include_str!("fixtures/gc-subtask.in"));
}

#[test]
fn gc_wait_and_poll_return_three_core_values() {
    run_fixture("gc-wait", include_str!("fixtures/gc-wait.in"));
    let input = std::path::Path::new("tests/guests/gc-wait.wat");
    let bytes = igata::component::read_component(input).unwrap();
    assert!(bytes.windows(2).any(|w| w == [0x46, 0x47]));
    let tmp = Scratch::new("gc-events");
    let path = tmp.0.join("events.wasm");
    std::fs::write(&path, bytes).unwrap();
    igata::generate(&path, &tmp.0.join("guest"), &Default::default()).unwrap();
    #[cfg(feature = "wit")]
    {
        let world = igata::component::wit(input).unwrap();
        assert!(world.contains("import later: async func"), "{world}");
        assert!(world.contains("export go: func() -> u32"), "{world}");
        assert_eq!(igata::component::wit(&path).unwrap(), world);
    }
    let bad = tmp.0.join("bad.wat");
    std::fs::write(
        &bad,
        "(component (core func (canon waitable-set.wait (memory 4294967295))))",
    )
    .unwrap();
    assert!(igata::generate(&bad, &tmp.0.join("bad"), &Default::default()).is_err());
}

#[test]
fn gc_array_constructors_check_storage_width_and_bounds() {
    run_fixture("gc-array", include_str!("fixtures/gc-array.in"));
    let tmp = Scratch::new("gc-array-binary");
    let bytes = igata::component::read_component(std::path::Path::new("tests/guests/gc-array.wat"))
        .unwrap();
    assert!(
        bytes
            .windows(12)
            .any(|w| w == [0x44, 0, 0, 0x44, 0, 1, 0x43, 0, 1, 0x45, 2, 0])
    );
    let binary = tmp.0.join("array.wasm");
    std::fs::write(&binary, bytes).unwrap();
    igata::generate(&binary, &tmp.0.join("guest"), &Default::default()).unwrap();
    #[cfg(feature = "wit")]
    assert!(
        igata::component::wit(&binary)
            .unwrap()
            .contains("export tab: func(i: u64) -> u32")
    );
    let bad = tmp.0.join("bad.wat");
    for (source, err) in [
        (
            "(core type (array i8)) (core type (array i16)) (core func (canon array.new-array 0 1))",
            "incompatible array constructor elements",
        ),
        (
            "(core type (struct)) (core func (canon array.new-array 0 0))",
            "requires an array type",
        ),
        (
            "(core type (array i8)) (core func (canon array.new-memory 0 0))",
            "unknown constructor source",
        ),
        (
            "(core type (array i8)) (core func (canon array.new-table 0 0))",
            "unknown constructor source",
        ),
        (
            "(core func (canon array.new-array 0 0)) (core type (array i8))",
            "unknown constructor array type",
        ),
    ] {
        std::fs::write(&bad, format!("(component (component {source}))")).unwrap();
        let result = igata::generate(&bad, &tmp.0.join("bad"), &Default::default()).unwrap_err();
        assert!(result.contains(err), "{result}");
    }
}

#[test]
fn gc_callback_and_stackful_lifts_return_reference_results() {
    run_fixture("gc-lift", include_str!("fixtures/gc-lift.in"));
    #[cfg(feature = "wit")]
    {
        let world =
            igata::component::wit(std::path::Path::new("tests/guests/gc-lift.wat")).unwrap();
        assert!(
            world.contains("export run: async func(s: string) -> string"),
            "{world}"
        );
        assert!(
            world.contains("export stack: async func(s: string) -> string"),
            "{world}"
        );
        assert!(!world.contains("stub"), "{world}");
    }
    let tmp = Scratch::new("gc-lift-invalid");
    let input = tmp.0.join("gc-lift.wat");
    for (from, to, expected) in [
        (
            "(param i32 i32 i32)",
            "(param i32 i32)",
            "invalid GC callback signature",
        ),
        (
            "(param \"s\" string)",
            "(param \"s\" u64)",
            "invalid async GC lift arguments",
        ),
        (
            "async gc (callback",
            "async gc gc (callback",
            "duplicate async GC lift option",
        ),
        (
            "(result i32)\n        local.get 0 global.set $msg i32.const 1",
            "(result i64)\n        local.get 0 global.set $msg i64.const 1",
            "GC callback requires",
        ),
    ] {
        let text = include_str!("guests/gc-lift.wat").replace(from, to);
        std::fs::write(&input, text).unwrap();
        let err = igata::generate(&input, &tmp.0.join("bad"), &Default::default()).unwrap_err();
        assert!(err.contains(expected), "{err}");
    }
}

#[test]
fn gc_async_parameters_spill_to_immutable_structs() {
    run_fixture("gc-spill", include_str!("fixtures/gc-spill.in"));
    let tmp = Scratch::new("gc-spill-invalid");
    let input = tmp.0.join("bad.wat");
    for (from, to) in [
        ("(field i8 i16", "(field (mut i8) i16"),
        ("(field i8 i16", "(field i8 i32"),
        ("(param \"q\" u32)", ""),
    ] {
        let text = include_str!("guests/gc-spill.wat").replace(from, to);
        std::fs::write(&input, text).unwrap();
        assert!(igata::generate(&input, &tmp.0.join("bad"), &Default::default()).is_err());
    }
}

#[test]
fn gc_resource_and_error_context_refs() {
    run_fixture("gc-handles", include_str!("fixtures/gc-handles.in"));
    let tmp = Scratch::new("gc-handle-binary");
    let input = tmp.0.join("gc-handles.wasm");
    let bytes =
        igata::component::read_component(std::path::Path::new("tests/guests/gc-handles.wat"))
            .unwrap();
    for code in [2, 3, 4, 0x1e] {
        assert!(bytes.windows(4).any(|v| v == [0x48, 1, 8, code]));
    }
    let start = bytes.windows(4).position(|v| v == [0x48, 1, 8, 2]).unwrap();
    for (offset, value) in [(1, 2), (2, 7), (3, 5), (4, 3)] {
        let mut malformed = bytes.clone();
        malformed[start + offset] = value;
        std::fs::write(&input, malformed).unwrap();
        assert!(igata::generate(&input, &tmp.0.join("bad"), &Default::default()).is_err());
    }
    let foreign = tmp.0.join("foreign.wat");
    std::fs::write(&foreign,r#"(component (import "r" (type $r (sub resource))) (core func (canon resource.new $r gc)))"#).unwrap();
    let err = igata::generate(&foreign, &tmp.0.join("foreign"), &Default::default()).unwrap_err();
    assert!(err.contains("local GC resource"), "{err}");
}

#[test]
fn gc_reference_resource_representations_survive_collection() {
    run_fixture("gc-object", include_str!("fixtures/gc-object.in"));
    let tmp = Scratch::new("gc-object-invalid");
    let input = tmp.0.join("invalid.wat");
    std::fs::write(
        &input,
        r#"(component
          (component $unused
            (type $r (resource (rep (ref any))))
            (export $pub "r" (type $r))
            (core module $m (func (export "f") (param i32)))
            (core instance $m (instantiate $m))
            (func (param "x" (tuple (borrow $pub))) (canon lift (core func $m "f"))))
          (core module $m (func (export "run")))
          (core instance $m (instantiate $m))
          (func (export "run") (canon lift (core func $m "run"))))"#,
    )
    .unwrap();
    let err = igata::generate(&input, &tmp.0.join("bad"), &Default::default()).unwrap_err();
    assert!(err.contains("local reference borrow"), "{err}");
    for (from, to) in [
        ("(rep (ref any))", "(rep (ref null any))"),
        ("(rep (ref any))", "(rep (ref eq))"),
        (
            "(param (ref any))\n      local.get 0 ref.cast",
            "(param (ref eq))\n      local.get 0 ref.cast",
        ),
        ("(dtor (core func $destroy))", "(dtor (core func 100))"),
    ] {
        let original = include_str!("guests/gc-object.wat");
        let bad = original.replacen(from, to, 1);
        assert_ne!(bad, original);
        std::fs::write(&input, bad).unwrap();
        assert!(igata::generate(&input, &tmp.0.join("bad"), &Default::default()).is_err());
    }
}

#[test]
fn resource64_preserves_destructor_and_host_representations() {
    run_fixture("resource64", include_str!("fixtures/resource64.in"));
    let tmp = Scratch::new("gc-borrow-width");
    let input = tmp.0.join("invalid.wat");
    for declaration in [
        "(type $r (resource (rep i64))) (export $pub \"r\" (type $r))",
        "(import \"r\" (type $pub (sub resource)))",
    ] {
        std::fs::write(
            &input,
            format!(
                r#"(component {declaration}
            (core module $m (func (export "f") (param i32)))
            (core instance $m (instantiate $m))
            (func (param "x" (borrow $pub)) (canon lift (core func $m "f") gc)))"#
            ),
        )
        .unwrap();
        let err = igata::generate(&input, &tmp.0.join("bad"), &Default::default()).unwrap_err();
        assert!(err.contains("GC canonical layout"), "{err}");
    }
}

#[test]
fn nested_core_module_uses_the_full_core_profile() {
    run_fixture(
        "component-core",
        r#"
use igata_guest::{ComponentValue,Instance,Limits};
fn main(){
 let mut instance=Instance::new((),Limits::default()).unwrap();
 assert_eq!(instance.invoke_component("check",&[]),Ok(Some(ComponentValue::Unsigned(42))));
}
"#,
    );
}

#[test]
fn gc_nested_calls_reuse_immutable_objects_and_isolate_mutation() {
    run_fixture("gc-reuse", include_str!("fixtures/gc-reuse.in"));
}

#[test]
fn gc_records_and_nested_tuples_flatten_to_core_multivalue_calls() {
    run_fixture("gc-flat", include_str!("fixtures/gc-flat.in"));
    let tmp = Scratch::new("gc-flat-invalid");
    let input = tmp.0.join("bad.wat");
    let body = include_str!("guests/gc-flat.wat");
    for (from, to) in [
        ("(tuple u8 string)", "(tuple u64 string)"),
        ("(field \"b\" u32)", "(field \"b\" string)"),
        (
            "(param i32 i32) (result i32 i32) local.get 1 local.get 0",
            "(param i32 i32) (result i32) local.get 1",
        ),
    ] {
        std::fs::write(&input, body.replace(from, to)).unwrap();
        assert!(igata::generate(&input, &tmp.0.join("bad"), &Default::default()).is_err());
    }
}

#[test]
fn gc_infers_async_shapes_without_core_type_hints() {
    run_fixture("gc-infer", include_str!("fixtures/gc-infer.in"));
    let tmp = Scratch::new("inferred-gc");
    let file = tmp.0.join("draft.wasm");
    // This lower is last in its section. Bare 0x08 cannot be a pinned
    // core-type option because it has no following type index.
    let mut binary = wat::parse_str(
        r#"(component
        (import "f" (func $f (param "v" u32)))
        (core func (canon lower (func $f) gc)))"#,
    )
    .unwrap();
    let index = binary
        .windows(5)
        .position(|s| s == [1, 0, 0, 1, 9])
        .unwrap()
        + 4;
    binary[index] = 8;
    std::fs::write(&file, &binary).unwrap();
    igata::generate(&file, &tmp.0.join("guest"), &Default::default()).unwrap();
    binary[index] = 10;
    std::fs::write(&file, &binary).unwrap();
    assert!(igata::generate(&file, &tmp.0.join("bad"), &Default::default()).is_err());
    let invalid = tmp.0.join("wrong-cell.wat");
    let module = include_str!("guests/gc-infer.wat")
        .replace("(field (mut (ref null $text)))", "(field (ref null $text))");
    std::fs::write(&invalid, module).unwrap();
    assert!(igata::generate(&invalid, &tmp.0.join("bad"), &Default::default()).is_err());
    #[cfg(feature = "wit")]
    {
        let world =
            igata::component::wit(std::path::Path::new("tests/guests/gc-infer.wat")).unwrap();
        assert!(
            world.contains("export run: async func(n: u32) -> string"),
            "{world}"
        );
    }
}

#[test]
fn forward_finite_inputs_to_pending_cross_instance_reads() {
    run_fixture("gc-forward", include_str!("fixtures/gc-forward.in"));
}

#[test]
fn gc_outer_core_type_aliases_preserve_recursive_group_members() {
    run_fixture("gc-outer", include_str!("fixtures/gc-outer.in"));
}

#[test]
fn gc_future_writes_distinguish_packed_and_full_width_flags() {
    run_fixture("gc-future-bits", include_str!("fixtures/gc-future-bits.in"));
}

#[test]
fn gc_infers_async_spills_and_compact_maps_across_parked_roots() {
    run_fixture("gc-async-map", include_str!("fixtures/gc-async-map.in"));
}

#[test]
fn static_root_imports_validate_unused_contracts_and_execute() {
    use igata::component::bind_imports;
    use std::{collections::BTreeMap, fs, process::Command};
    let input = include_bytes!("fixtures/link-consumer.wat");
    let module = include_bytes!("fixtures/link-counter.wat");
    let worker = wat::parse_str(include_str!("fixtures/link-worker.wat")).unwrap();
    let modules = BTreeMap::from([("counter".to_string(), module.to_vec())]);
    let children = BTreeMap::from([("worker".to_string(), worker.clone())]);
    let partial = bind_imports(input, &modules).unwrap();
    let bound = bind_imports(&partial, &children).unwrap();
    assert!(bind_imports(input, &BTreeMap::from([("echo".into(), worker.clone())])).is_err());
    assert!(bind_imports(input, &BTreeMap::from([("counter".into(), worker.clone())])).is_err());
    assert!(bind_imports(input, &BTreeMap::from([("absent".into(), worker.clone())])).is_err());
    let unused = br#"(component
        (core type $mod (module (export "missing" (func))))
        (import "counter" (core module (type $mod))))"#;
    assert!(
        bind_imports(unused, &modules)
            .unwrap_err()
            .contains("ascribed")
    );
    let unused = br#"(component
        (type $child (component (export "missing" (func))))
        (import "worker" (component (type $child))))"#;
    assert!(
        bind_imports(unused, &children)
            .unwrap_err()
            .contains("ascribed")
    );
    let scratch = Scratch::new("linked");
    let dir = &scratch.0;
    fs::write(dir.join("consumer.wat"), input).unwrap();
    fs::write(dir.join("counter.wat"), module).unwrap();
    fs::write(dir.join("worker.wasm"), worker).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_igata"))
        .current_dir(dir)
        .args([
            "link-component",
            "consumer.wat",
            "--import",
            "counter=counter.wat",
            "--import",
            "worker=worker.wasm",
            "-o",
            "bound.wasm",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let path = dir.join("bound.wasm");
    assert_eq!(fs::read(&path).unwrap(), bound);
    run_input(
        "linked",
        &path,
        r#"
        use igata_guest::{component::MODULE_EXPORTS, ComponentValue as V, Instance, Limits};
        fn main() {
            assert_eq!(MODULE_EXPORTS, &["binding0"]);
            let mut vm = Instance::new((), Limits::default()).unwrap();
            assert_eq!(vm.invoke_component("next", &[]), Ok(Some(V::Unsigned(71))));
            assert_eq!(vm.invoke_component("job#step", &[]), Ok(Some(V::Unsigned(73))));
        }
    "#,
    );
}

#[test]
fn error_contexts_obey_language_profile() {
    let input = std::path::Path::new("tests/guests/error-policy.wat");
    run_input("error-full", input, include_str!("fixtures/error-full.in"));
    run_profile(
        "error-deterministic",
        input,
        include_str!("fixtures/error-deterministic.in"),
        "deterministic",
    );
    run_profile(
        "gc-error-deterministic",
        std::path::Path::new("tests/guests/gc-channel.wat"),
        include_str!("fixtures/gc-error-deterministic.in"),
        "deterministic",
    );
}

#[test]
fn preview_poll_waits_for_timers_without_blocking_cooperative_callers() {
    run_fixture("preview-wait", include_str!("fixtures/preview-wait.in"));
}

#[test]
fn interleaved_waitable_sets_have_independent_delivery_order() {
    run_fixture("fair-poll", include_str!("fixtures/fair-poll.in"));
}

#[test]
fn stream_round_trip_between_memory32_and_memory64() {
    run_input(
        "memory-stream",
        std::path::Path::new("scripts/workloads/component_memory.wat"),
        include_str!("fixtures/memory-stream.in"),
    );
}

#[test]
fn canonical_strings_encode_directly_in_both_memory_widths() {
    run_input(
        "direct-strings",
        std::path::Path::new("scripts/workloads/component_text.wat"),
        include_str!("fixtures/direct-strings.in"),
    );
}

#[test]
fn static_bindings_preserve_draft_event_signatures() {
    use igata::component::{bind_imports, read_component};
    use std::{collections::BTreeMap, fs, path::Path};

    let input = br#"(component
        (type $child (component (export "run" (func (result u32)))))
        (import "worker" (component $w (type $child)))
        (core type $empty (module))
        (import "late" (core module (type $empty)))
        (instance $child (instantiate $w))
        (export "child" (instance $child)))"#;
    let provider = include_str!("fixtures/link-event.wat");
    let binary = read_component(Path::new("tests/fixtures/link-event.wat")).unwrap();
    let bind = |data| bind_imports(input, &BTreeMap::from([("worker".to_string(), data)]));
    let partial = bind(provider.as_bytes().to_vec()).unwrap();
    assert_eq!(bind(binary).unwrap(), partial);
    let mismatch = provider.replace("(result u32)", "(result s32)");
    assert!(bind(mismatch.into_bytes()).is_err());
    let malformed = provider.replace("(result i32 i32 i32)", "(result i32 i32)");
    assert!(bind(malformed.into_bytes()).is_err());

    let providers = BTreeMap::from([("late".into(), b"(module)".to_vec())]);
    let bound = bind_imports(&partial, &providers).unwrap();
    let scratch = Scratch::new("linked-event");
    let file = scratch.0.join("linked.wasm");
    fs::write(&file, bound).unwrap();
    run_input("event-guest", &file, include_str!("fixtures/link-event.in"));
}
