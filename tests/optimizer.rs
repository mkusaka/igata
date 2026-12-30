use std::{fs, process::Command};

fn guest(name: &str, module: &str, driver: &str, profile_funcs: bool) {
    let dir = std::env::temp_dir().join(format!("igata-opt-{name}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let wat = dir.join("guest.wat");
    fs::write(&wat, module).unwrap();
    let out = dir.join("out");
    igata::generate(
        &wat,
        &out,
        &igata::Options {
            profile_funcs,
            ..Default::default()
        },
    )
    .unwrap();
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
    assert!(!source.contains("Step::Tail(0,"));
    if name == "descending" {
        assert_eq!(source.matches("let ready=funded.min(available/").count(), 6);
    }
    if name == "wide-counter-fill" {
        assert_eq!(
            source.matches("let writable=len.saturating_sub(d)").count(),
            2
        );
        assert_eq!(source.matches("rt.tick(64*14)").count(), 2);
        assert_eq!(source.matches(".wrapping_sub(trips);").count(), 2);
        assert_eq!(source.matches("=u64::from(x[1]!=0);").count(), 2);
    }
    if name == "multibulk" {
        assert_eq!(source.matches("rt.copy_between(").count(), 4);
        assert_eq!(source.matches("let ready=funded.min(available/").count(), 7);
        assert!(source.contains("rt.extra[0].memory[d as usize..end].fill"));
    }
    if name == "identities" {
        assert!(source.contains("=(if x[2] as u32 != 0 {x[0]} else {x[1]}) as u32 as u64;"));
        assert!(source.contains(concat!(
            "if x[5] as u32 != 0 {if x[3] as u32 != 0 {x[0]} else {x[1]}}",
            " else {if x[4] as u32 != 0 {x[1]} else {x[2]}}",
        )));
    }
    if name == "reductions" {
        assert_eq!(source.matches("let words=").count(), 72);
    }
    if name == "rotations" {
        assert_eq!(source.matches("let prefix=extra").count(), 24);
    }
    if name == "pretest" {
        assert_eq!(source.matches("for _ in 0..=extra").count(), 4);
    }
    if matches!(name, "bulk" | "bulk64") {
        assert_eq!(source.matches("let ready=funded.min(available/").count(), 2);
        assert_eq!(
            source.matches("let writable=len.saturating_sub(d)").count(),
            10
        );
        assert_eq!(source.matches("rt.tick(64*12)").count(), 10);
        assert_eq!(source.matches("rt.can_batch_without_poll()").count(), 12);
        if name == "bulk64" {
            assert!(!source.contains("min(1<<32)"));
        }
    }
    fs::write(out.join("src/main.rs"), driver).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
            .arg(out.join("Cargo.toml"))
            .env("CARGO_PROFILE_DEV_PANIC", "abort")
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn tail_profile_and_scalar_effects() {
    let mut wat = include_str!("fixtures/passes.wat")
        .trim_end()
        .strip_suffix(')')
        .unwrap()
        .to_owned();
    wat.push_str(
        r#"
      (func (export "old") (param i32 i32) (result i32 i32)
        local.get 0 local.get 1 i32.add
        local.get 1 local.set 0 local.get 0)
      (func (export "trap") (param i32) (result i32) (local i32)
        i32.const 8 local.get 0 i32.div_u local.set 1
        i32.const 10 local.set 1 local.get 1)
      (func (export "tee") (param i32) (result i32 i32) (local i32)
        local.get 0 local.tee 1
        i32.const -1 local.set 1 local.get 1)
      (func (export "caught") (param i32) (result i32)
        block (result i32)
          i32.const 42 local.get 0 br_if 0
          drop i32.const 5 local.set 0 local.get 0
        end)
      (func (export "div") (param i32) (result i32 i32)
        local.get 0 i32.const 7 i32.div_s
        local.get 0 i32.const -1 i32.rem_s)
      (func (export "overflow") (param i64) (result i64)
        local.get 0 i64.const -1 i64.div_s)
      (func (export "deep") (param i64) (result i64)
        local.get 0 "#,
    );
    wat.push_str(&"i64.const 1 i64.add ".repeat(1024));
    wat.push_str("i64.popcnt))");
    guest(
        "scalars",
        &wat,
        r#"
        use igata_guest::{Instance, Limits, Trap};
        fn main() {
            let mut vm=Instance::new((),Limits{max_call_depth:0,..Limits::default()}).unwrap();
            assert_eq!(vm.export_tail(0,20000),vm.export_scan(0,20000));
            assert_eq!(vm.rt.function_counts[0],20001);
            assert_eq!(vm.export_old(5,17),Ok((22,17)));
            assert_eq!(vm.export_tee(17),Ok((17,-1)));
            assert_eq!(vm.export_trap(0),Err(Trap::IntegerDivisionByZero));
            assert_eq!(vm.export_trap(2),Ok(10));
            assert_eq!(vm.export_caught(0),Ok(5));
            assert_eq!(vm.export_caught(-1),Ok(42));
            assert_eq!(vm.export_deep(-1025),Ok(64));
            assert_eq!(vm.invoke("div",&[0x8000_0000]),Ok(vec![(i32::MIN/7) as u32 as u64,0]));
            assert_eq!(vm.export_overflow(i64::MIN),Err(Trap::IntegerOverflow));
            assert_eq!(vm.export_overflow(123),Ok(-123));
            vm.rt.limits.fuel=100;
            assert_eq!(vm.export_tail(7,-1),Err(Trap::FuelExhausted));
            vm.rt.limits.fuel=100;
            assert_eq!(vm.export_tail(9,0),Ok(9));
        }
    "#,
        true,
    )
}

#[test]
fn self_tail_reinitializes_both_halves_and_reference_locals() {
    guest(
        "vector",
        r#"(module
      (func $again (export "again") (param v128 i32) (result v128) (local v128 funcref)
        local.get 2 v128.any_true if unreachable end
        local.get 3 ref.is_null i32.eqz if unreachable end
        local.get 1 if
          local.get 0 local.set 2
          ref.func $again local.set 3
          local.get 0 v128.const i64x2 1 7 i64x2.add
          local.get 1 i32.const 1 i32.sub return_call $again
        end local.get 0)
      (elem declare func $again))"#,
        r#"
      use igata_guest::{Instance,Limits};
      fn main(){
          let mut vm=Instance::new((),Limits{max_call_depth:0,..Limits::default()}).unwrap();
          assert_eq!(vm.invoke128("again",&[1u128<<127,1000]),Ok(vec![(1u128<<127)+(7000u128<<64)+1000]));
      }"#,
        false,
    );
}

#[test]
fn profile_places_aliases_and_cold_functions_in_separate_packages() {
    let root = std::env::temp_dir().join(format!("igata-opt-profile-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let input = root.join("module.wat");
    fs::write(
        &input,
        r#"(module
      (func (export "cold") (result i32) i32.const 55)
      (func (export "hot") (result i32) i32.const 17)
      (func (export "alias") (result i32) i32.const 17)
      (func (export "cold2") (result i32) i32.const 42))"#,
    )
    .unwrap();
    let opts = igata::Options {
        jobs: 1,
        split_crates: 2,
        hot_funcs: vec![2],
        ..Default::default()
    };
    let out = root.join("out");
    igata::generate(&input, &out, &opts).unwrap();
    let manifest = fs::read_to_string(out.join("Cargo.toml")).unwrap();
    assert!(manifest.contains("[profile.release.package.igata-group1]\nopt-level = \"s\""));
    assert!(!manifest.contains("[profile.release.package.igata-group0]"));
    let speed = root.join("speed");
    igata::generate(
        &input,
        &speed,
        &igata::Options {
            profile: "speed".into(),
            ..opts
        },
    )
    .unwrap();
    assert!(
        !fs::read_to_string(speed.join("Cargo.toml"))
            .unwrap()
            .contains("[profile.release.package.")
    );
    for i in 0..2 {
        let group = fs::read_to_string(out.join(format!("src/group{i}.rs"))).unwrap();
        let parts = group
            .lines()
            .filter_map(|line| line.strip_prefix("include!(\"")?.strip_suffix("\");"))
            .map(|file| fs::read_to_string(out.join("src").join(file)).unwrap())
            .collect::<String>();
        assert_eq!(parts.contains("pub fn f1("), i == 0);
        assert_eq!(parts.contains("pub fn f0("), i == 1);
        assert_eq!(parts.contains("pub fn f3("), i == 1);
    }
    fs::write(
        out.join("src/main.rs"),
        r#"
        use igata_guest::{Instance, Limits};
        fn main(){
            let mut g=Instance::new((),Limits::default()).unwrap();
            assert_eq!(g.export_cold(),Ok(55));
            assert_eq!(g.export_hot(),Ok(17));
            assert_eq!(g.export_alias(),Ok(17));
            assert_eq!(g.export_cold2(),Ok(42));
        }
    "#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args([
                "run",
                "--offline",
                "--release",
                "--quiet",
                "-j1",
                "--manifest-path"
            ])
            .arg(out.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn contiguous_loops_preserve_first_trap_and_partial_writes() {
    check_contiguous("bulk", include_str!("fixtures/contiguous.wat"));
}

#[test]
fn memory64_batches_preserve_full_addresses_and_first_trap() {
    check_contiguous("bulk64", include_str!("fixtures/contiguous64.wat"));
}

#[test]
fn memory64_fill_preserves_wide_countdown() {
    let mut wat = String::from("(module (memory i64 1)");
    for (name, stride, store, step, literal) in [
        ("byte", 1, "i64.store8", "i64.sub", "i64.const 1"),
        ("word", 8, "i64.store", "i64.add", "i64.const -1"),
    ] {
        for (kind, decrement) in [("batch", literal), ("scalar", "local.get 3")] {
            wat.push_str(&format!(
                r#"
                (func (export "{kind}_{name}") (param i64 i64 i64 i64) (result i64)
                    loop
                        local.get 0 local.get 2 {store} offset=3
                        local.get 0 i64.const {stride} i64.add local.set 0
                        local.get 1 {decrement} {step} local.tee 1 i64.eqz i32.eqz br_if 0
                    end local.get 0)"#
            ));
        }
    }
    wat.push(')');
    guest(
        "wide-counter-fill",
        &wat,
        r#"
        use igata_guest::{Instance, Limits, Trap};
        use std::sync::atomic::Ordering;

        fn main() {
            let mut batch = Instance::new((), Limits::default()).unwrap();
            let mut scalar = Instance::new((), Limits::default()).unwrap();
            for polling in [false, true] {
                let token = polling.then(|| batch.rt.limits.cancel.clone());
                assert_eq!(batch.rt.can_batch_without_poll(), !polling);
                for (fast, control, delta) in [
                    ("batch_byte", "scalar_byte", 1),
                    ("batch_word", "scalar_word", u64::MAX),
                ] {
                    for dst in [0, 5, 65_017, 65_531, 65_535, 1 << 32, u64::MAX - 2] {
                        for count in [0, 1, 63, 64, 65, 128, (1 << 32) + 64, u64::MAX] {
                            let args = [dst, count, 0x0123_4567_89ab_cdef, delta];
                            for fuel in [0, 13, 15, 14 * 63 + 1, 14 * 64 + 1, 14 * 65 + 2, 4096] {
                                batch.rt.memory.fill(0x55);
                                scalar.rt.memory.fill(0x55);
                                batch.rt.limits.fuel = fuel;
                                scalar.rt.limits.fuel = fuel;
                                assert_eq!(
                                    batch.invoke(fast, &args),
                                    scalar.invoke(control, &args),
                                    "{fast} {args:?} {fuel} polling={polling}",
                                );
                                assert_eq!(batch.rt.limits.fuel, scalar.rt.limits.fuel);
                                assert!(batch.rt.memory == scalar.rt.memory);
                            }
                        }
                    }
                }
                drop(token);
            }
            let token = batch.rt.limits.cancel.clone();
            token.store(true, Ordering::Relaxed);
            for name in ["batch_byte", "batch_word"] {
                batch.rt.memory.fill(0x55);
                batch.rt.limits.fuel = 4096;
                assert_eq!(batch.invoke(name, &[5, 128, 0, 1]), Err(Trap::Cancelled));
                assert!(batch.rt.memory.iter().all(|&byte| byte == 0x55));
                assert_eq!(batch.rt.limits.fuel, 4096);
            }
        }
        "#,
        false,
    );
}

fn check_contiguous(name: &str, fixture: &str) {
    let mut wat = fixture.trim_end().strip_suffix(')').unwrap().to_owned();
    let ptr = if name == "bulk64" { "i64" } else { "i32" };
    for (width, store) in [(2, "i64.store16"), (4, "i64.store32"), (8, "i64.store")] {
        wat.push_str(&format!(r#"
        (func (export "fill{width}") (param $d {ptr}) (param i32) (param $n i32) (param $unit i32) (result {ptr})
            loop
                local.get $d i64.const 0xabababababababab {store} offset=3
                local.get $d {ptr}.const {width} {ptr}.add local.set $d
                local.get $n i32.const 1 i32.sub local.tee $n br_if 0
            end local.get $d)"#));
    }
    for (name, width, ty, val, store) in [
        ("word", 2, "i64", "local.get 1", "i64.store16"),
        ("dword", 4, "i64", "local.get 1", "i64.store32"),
        ("qword", 8, "i64", "local.get 1", "i64.store"),
        ("constant", 8, "i64", "i64.const -42", "i64.store"),
        ("single", 4, "i64", "f32.const -0", "f32.store"),
        ("double", 8, "i64", "f64.const nan:0x100", "f64.store"),
    ] {
        wat.push_str(&format!(r#"
        (func (export "fill{name}") (param $d {ptr}) (param {ty}) (param $n i32) (param $unit i32) (result {ptr})
            loop
                local.get $d {val} {store} offset=3
                local.get $d {ptr}.const {width} {ptr}.add local.set $d
                local.get $n i32.const 1 i32.sub local.tee $n br_if 0
            end local.get $d)"#));
    }
    let body = wat.split_once(')').unwrap().1;
    let mut scalar = body
        .replace("(export \"", "(export \"scalar_")
        .replace("local.get $n i32.const 1", "local.get $n local.get $unit");
    scalar.push(')');
    wat.push_str(&scalar);
    guest(
        name,
        &wat,
        &r#"
        use igata_guest::{Instance, Limits, Trap};
        fn main(){
            let mut fast=Instance::new((),Limits::default()).unwrap();
            let mut slow=Instance::new((),Limits::default()).unwrap();
            let original=(0..65536).map(|i|(i*37) as u8).collect::<Vec<_>>();
            for name in ["copy","fill","sum","fill2","fill4","fill8","fillword","filldword","fillqword","fillconstant","fillsingle","filldouble"] {
                let reference=format!("scalar_{name}");
                let mut addresses=vec![(0,500),(1,0),(0,1),(0,2),(2000,0),(64800,1),(65510,10),
                              (3,65512),(65535,65535),(u32::MAX as u64,0),(2,u32::MAX as u64)];
                if name == "fillqword" { addresses.push((1,0x0123456789abcdef)); }
                if MEMORY64 {
                    // Include pointers whose lower half alone would be valid,
                    // as well as base+offset and end-of-span overflow.
                    if name!="sum" {
                        addresses.extend([(1<<32,0),(u64::MAX-1,7),(u64::MAX,3)]);
                    }
                    if !name.starts_with("fill") {
                        addresses.extend([(0,(1<<32)+1),(10,1<<63),(20,u64::MAX)]);
                    }
                }
                for (d,s) in addresses {
                    for n in [0,1,2,4,63,64,65,128,129,u32::MAX] {
                        let args=[d,s,n as u64,1];
                        for fuel in [0,1,13,14,15,18,32,33,34,35,47,63,64,100,250,511,768,769,780,781,1024,1536,1537,1548,1549,2048,4096] {
                            fast.rt.memory.copy_from_slice(&original);
                            slow.rt.memory.copy_from_slice(&original);
                            fast.rt.limits.fuel=fuel;
                            slow.rt.limits.fuel=fuel;
                            let a=fast.invoke(name,&args);
                            let b=slow.invoke(&reference,&args);
                            assert_eq!(a,b,"{name} {args:?} {fuel}");
                            assert_eq!(fast.rt.limits.fuel,slow.rt.limits.fuel);
                            assert!(fast.rt.memory==slow.rt.memory,"{name} {args:?} {fuel}");
                        }
                    }
                }
            }
            for mode in 0..5 {
                let mut vm=Instance::new((),Limits::default()).unwrap();
                let mut token=None;
                let mut weak=None;
                match mode {
                    1=>token=Some(vm.rt.limits.cancel.clone()),
                    2=>weak=Some(std::sync::Arc::downgrade(&vm.rt.limits.cancel)),
                    3=>vm.rt.set_request_cancel(Some(Default::default())),
                    4=>vm.rt.limits.deadline=Some(std::time::Instant::now()+std::time::Duration::from_secs(60)),
                    _=>{}
                }
                assert_eq!(vm.rt.can_batch_without_poll(),mode==0);
                for count in [127,128,129,255,256,257,4095,8193] {
                    for (dst,fuel) in [(3,u64::MAX),(3,12*255+1),(65000,12*8192)] {
                        let args=[dst,0xcc,count,1];
                        vm.rt.memory.copy_from_slice(&original);
                        slow.rt.memory.copy_from_slice(&original);
                        vm.rt.limits.fuel=fuel;
                        slow.rt.limits.fuel=fuel;
                        assert_eq!(vm.invoke("fill",&args),slow.invoke("scalar_fill",&args));
                        assert_eq!(vm.rt.limits.fuel,slow.rt.limits.fuel);
                        assert!(vm.rt.memory==slow.rt.memory);
                    }
                }
                drop((token,weak));
            }
            // Host-side truncation must not allow a stale declaration
            // to bypass range checks on a partially completed operation.
            fast.rt.memory.truncate(7);
            fast.rt.limits.fuel=1000;
            assert_eq!(fast.invoke("fill",&[3,7,10,1]),Err(Trap::MemoryOutOfBounds));
            assert_eq!(&fast.rt.memory[3..],&[7;4]);
        }
    "#.replace("MEMORY64", if name=="bulk64" { "true" } else { "false" }),
        false,
    );
}

#[test]
fn binary16_placeholders_are_neither_fused_nor_aliased_with_f32() {
    let root = std::env::temp_dir().join(format!("igata-opt-f16-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let input = root.join("loop.wasm");
    let out = root.join("guest");
    let mut wat = String::from("(module (memory 1)");
    for (name, placeholder) in [("half", 128), ("single", 129)] {
        wat.push_str(&format!(r#"
          (func (export "{name}") (param $d i32) (param $s i32) (param $n i32)
            loop $again
              local.get $d local.get $s f32.load offset={placeholder} align=2 f32.store offset={placeholder} align=2
              local.get $s i32.const 4 i32.add local.set $s
              local.get $d i32.const 4 i32.add local.set $d
              local.get $n i32.const 1 i32.sub local.tee $n br_if $again
            end)"#));
    }
    wat.push(')');
    let mut bytes = wat::parse_str(wat).unwrap();
    // The f32 immediates deliberately use a valid padded alignment encoding
    // so its entire body matches the temporary binary16 validation form.
    for (op, half) in [(0x2a, 0x30), (0x38, 0x31)] {
        for (placeholder, replacement) in [(128, [0xfc, half, 1, 0]), (129, [op, 0x81, 0, 0])] {
            let at = bytes
                .windows(4)
                .position(|window| window == [op, 1, placeholder, 1])
                .unwrap();
            bytes[at..at + 4].copy_from_slice(&replacement);
        }
    }
    fs::write(&input, bytes).unwrap();
    igata::compile(&input, &out).unwrap();
    let code = fs::read_to_string(out.join("src/part0.rs")).unwrap();
    assert_eq!(code.matches("rt.memory.copy_within(").count(), 1);
    fs::write(
        out.join("src/main.rs"),
        r#"
        use igata_guest::{Instance, Limits, Trap};
        fn main() {
            let mut g=Instance::new((),Limits::default()).unwrap();
            g.rt.memory.fill(0xaa);
            let data=[0x00,0x3c,0x13,0x14,0x00,0x80,0x15,0x16];
            g.rt.memory[..8].copy_from_slice(&data);
            g.export_single(100,0,2).unwrap();
            assert_eq!(&g.rt.memory[100..108],&data);
            g.export_half(200,0,2).unwrap();
            assert_eq!(&g.rt.memory[200..208],&[0,0x3c,0xaa,0xaa,0,0x80,0xaa,0xaa]);
            g.export_half(65530,0,2).unwrap();
            assert_eq!(&g.rt.memory[65530..],&[0,0x3c,0xaa,0xaa,0,0x80]);
            assert_eq!(g.export_single(65530,0,2),Err(Trap::MemoryOutOfBounds));
            assert_eq!(&g.rt.memory[65530..],&[0,0x3c,0x13,0x14,0,0x80]);
        }
    "#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
            .arg(out.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn skewed_worker_batches_are_deterministic() {
    use std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    };
    fn tree(root: &Path, sub: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(root.join(sub)).unwrap() {
            let entry = entry.unwrap();
            let path = sub.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                tree(root, &path, files);
            } else {
                files.insert(path, fs::read(entry.path()).unwrap());
            }
        }
    }
    let dir = std::env::temp_dir().join(format!("igata-opt-workers-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("worker.wat");
    let mut module = String::from("(module");
    for i in 0..18 {
        let steps = " i32.const 1 i32.add".repeat(550 - i * 10);
        module.push_str(&format!(
            r#"(func (export "f{i}") (param i32) (result i32) local.get 0{steps})"#
        ));
    }
    let generate = |jobs, bad| {
        let dest = dir.join(format!("{jobs}-{bad}"));
        igata::generate(
            &input,
            &dest,
            &igata::Options {
                jobs,
                split_crates: 3,
                split: 2,
                ..Default::default()
            },
        )
        .map(|_| {
            let mut files = BTreeMap::new();
            tree(&dest, Path::new(""), &mut files);
            files
        })
        .map_err(|err| err.to_string())
    };
    fs::write(&input, format!("{module})")).unwrap();
    let single = generate(1, false).unwrap();
    assert!(!single.is_empty());
    assert_eq!(single, generate(4, false).unwrap());
    // Place a short invalid body before a larger one likely to be scheduled first.
    fs::write(
        &input,
        format!(
            "{module}(func (result i32) f32.const 0)(func {} i32.add))",
            " nop".repeat(4096)
        ),
    )
    .unwrap();
    assert_eq!(
        generate(1, true).unwrap_err(),
        generate(4, true).unwrap_err()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn zero_tested_batches_preserve_partial_charges_and_profile_counts() {
    let mut module = String::from("(module");
    for (suffix, ty, step, op) in [
        ("", "i32", "i32.const 1", "sub"),
        ("_ref", "i32", "local.get 0", "sub"),
        ("64", "i64", "i64.const -1", "add"),
        ("64_ref", "i64", "local.get 0", "add"),
    ] {
        module.push_str(&format!(
            r#"
        (func $tail{suffix} (export "tail{suffix}") (param {ty} {ty} {ty}) (result {ty}) (local i32)
            local.get 2 {ty}.eqz if local.get 1 return end
            local.get 3 if unreachable end
            i32.const 1 local.set 3
            local.get 0 local.get 1 local.get 2 {ty}.mul
            local.get 2 {step} {ty}.{op} return_call $tail{suffix})
        (func (export "scan{suffix}") (param {ty} {ty} {ty}) (result {ty})
            block loop
              local.get 2 {ty}.eqz br_if 1
              local.get 1 local.get 2 {ty}.mul local.set 1
              local.get 2 {step} {ty}.{op} local.set 2 br 0
            end end local.get 1)"#
        ));
    }
    module.push_str(
        r#"
        (func (export "trap") (param i32) (result i32)
            block loop
              local.get 0 i32.eqz br_if 1
              i32.const 1 local.get 0 i32.const 3 i32.sub i32.div_u drop
              local.get 0 i32.const 1 i32.sub local.set 0 br 0
            end end local.get 0)
        (func (export "reset") (param i32) (result i32)
            block loop
              local.get 0 i32.eqz br_if 1
              i32.const 1 local.set 0
              local.get 0 i32.const 1 i32.sub local.set 0 br 0
            end end local.get 0))"#,
    );
    guest(
        "pretest",
        &module,
        r#"
        use igata_guest::{Instance, Limits, Trap};
        fn main(){
            let mut vm=Instance::new((),Limits::default()).unwrap();
            for (i,name) in [(0,"tail"),(1,"scan"),(4,"tail64"),(5,"scan64")] {
                let step=if i<4{1}else{u64::MAX};
                let reference=format!("{name}_ref");
                for n in [0,1,2,63,64,65,127,128,129,257,0x8000_0000,u32::MAX as u64,1<<32,(1<<32)+1,1<<63,u64::MAX] {
                    for fuel in (0..=1300).chain([4096,8192]) {
                        let mut check=|func:&str,index:usize| {
                            vm.rt.limits.fuel=fuel;
                            vm.rt.function_counts.fill(0);
                            let value=vm.invoke(func,&[step,7,n]);
                            (value,vm.rt.limits.fuel,vm.rt.function_counts[index])
                        };
                        assert_eq!(check(name,i),check(&reference,i+2),"{name} {n} {fuel}");
                    }
                }
            }
            vm.rt.limits.fuel=10000;
            assert_eq!(vm.export_trap(64),Err(Trap::IntegerDivisionByZero));
            assert_eq!(vm.export_reset(90),Ok(0));
            vm.rt.function_counts[0]=u64::MAX-1;
            vm.export_tail(1,2,65).unwrap();
            assert_eq!(vm.rt.function_counts[0],u64::MAX);
        }
    "#,
        true,
    );
}

#[test]
fn mixed_memory_batches_match_scalar_traps_fuel_and_bytes() {
    let mut wat = String::from("(module (memory 1) (memory i64 1) (memory 1) (memory 1 1 shared)");
    for (di, si) in [
        (0, 1),
        (1, 0),
        (1, 1),
        (2, 1),
        (1, 2),
        (2, 2),
        (3, 2),
        (1, 3),
    ] {
        let dst = if di == 1 { "i64" } else { "i32" };
        let src = if si == 1 { "i64" } else { "i32" };
        for (prefix, step) in [("", "i32.const 1"), ("slow", "local.get 3")] {
            wat.push_str(&format!(
                r#"
            (func (export "{prefix}c{di}{si}") (param {dst} {src} i32 i32) (result {dst})
              loop
                local.get 0 local.get 1 i32.load {si} offset=1 i32.store {di} offset=2
                local.get 1 {src}.const 4 {src}.add local.set 1
                local.get 0 {dst}.const 4 {dst}.add local.set 0
                local.get 2 {step} i32.sub local.tee 2 br_if 0
              end local.get 0)"#
            ));
        }
    }
    for (prefix, step) in [("", "i32.const 1"), ("slow", "local.get 3")] {
        wat.push_str(&format!(
            r#"
            (func (export "{prefix}fill") (param i64 i32 i32 i32) (result i64)
              loop
                local.get 0 local.get 1 i32.store8 1
                local.get 0 i64.const 1 i64.add local.set 0
                local.get 2 {step} i32.sub local.tee 2 br_if 0
              end local.get 0)
            (func (export "{prefix}sum") (param i32 i32 i32 i32) (result i32)
              loop
                local.get 0 local.get 1 i32.load 2 i32.add local.set 0
                local.get 1 i32.const 4 i32.add local.set 1
                local.get 2 {step} i32.sub local.tee 2 br_if 0
              end local.get 0)"#
        ));
    }
    wat.push(')');
    guest(
        "multibulk",
        &wat,
        r#"
    use igata_guest::{Instance,Limits};
    fn main() {
        let mut fast=Instance::new((),Limits::default()).unwrap();
        let mut slow=Instance::new((),Limits::default()).unwrap();
        let data=(0..65536).map(|n|(n*37+11) as u8).collect::<Vec<_>>();
        for name in ["c01","c10","c11","c21","c12","c22","fill","sum"]{
            let reference=format!("slow{name}");
            for (d,s) in [(0,32),(4,1),(0,0),(65000,0),(0,65000),(65535,65535),
                          (u32::MAX as u64,0),(0,u32::MAX as u64),(1<<32,0),(0,1<<32),
                          (u64::MAX,u64::MAX)] {
                for (n,fuel) in [(0,1101),(17,18),(35,4096),(150,1300),(150,9000),(256,9000)]{
                    for vm in [&mut fast,&mut slow]{
                        vm.rt.memory.fill(7);
                        vm.rt.extra[0].memory.copy_from_slice(&data);
                        vm.rt.extra[1].memory.fill(33);
                        vm.rt.limits.fuel=fuel;
                    }
                    let args=[d,s,n,1];
                    assert_eq!(fast.invoke(name,&args),slow.invoke(&reference,&args),"{name} {args:?}");
                    assert_eq!(fast.rt.limits.fuel,slow.rt.limits.fuel,"{name} {args:?}");
                    for i in 0..3 {
                        assert!(fast.rt.memory_at(i)==slow.rt.memory_at(i),"{name} {args:?} memory {i}");
                    }
                }
            }
        }
    }
    "#,
        false,
    );
}

#[test]
fn rotation_groups_keep_scalar_fuel_counts_and_width() {
    use std::fmt::Write;
    let mut wat = String::from(
        "(module (global $i32 (mut i32) (i32.const 1)) (global $i64 (mut i64) (i64.const 1))",
    );
    let mut n = 0;
    for ty in ["i32", "i64"] {
        for rot in ["rotl", "rotr"] {
            for (op, amount) in [("xor", -7), ("or", 33), ("and", 64)] {
                let expr =
                    format!("local.get 0 {ty}.const {amount} {ty}.{rot} local.get 1 {ty}.{op}");
                for tail in [false, true] {
                    for slow in [false, true] {
                        let step = if slow {
                            format!("global.get ${ty}")
                        } else {
                            format!("{ty}.const 1")
                        };
                        let dec = format!("local.get 1 {step} {ty}.sub");
                        write!(
                            wat,
                            r#"(func $f{n} (export "f{n}") (param {ty} {ty}) (result {ty})"#
                        )
                        .unwrap();
                        if tail {
                            write!(wat,"(local i32) local.get 1 {ty}.eqz if local.get 0 return end local.get 2 if unreachable end i32.const 13 local.set 2 {expr} {dec} return_call $f{n})").unwrap();
                        } else {
                            write!(wat,"block loop local.get 1 {ty}.eqz br_if 1 {expr} local.set 0 {dec} local.set 1 br 0 end end local.get 0)").unwrap();
                        }
                        n += 1;
                    }
                }
            }
        }
    }
    wat.push(')');
    guest(
        "rotations",
        &wat,
        r#"
        use igata_guest::{Instance,Limits};
        fn main(){
            let mut vm=Instance::new((),Limits::default()).unwrap();
            for i in (0..48).step_by(2) {
                for seed in [0,1,0xabcdef07,0x7fff0000ffffeeee,u64::MAX] {
                    for n in [0,1,3,4,5,7,8,9,62,63,64,65,127,128,129,513,1<<32,u64::MAX] {
                        for fuel in [0,1,11,15,16,62,63,64,65,66,127,128,129,999,4096,12000] {
                            let mut run=|id:usize| {
                                vm.rt.limits.fuel=fuel;
                                vm.rt.function_counts.fill(0);
                                let r=vm.invoke(&format!("f{id}"),&[seed,n]);
                                (r,vm.rt.limits.fuel,vm.rt.function_counts[id])
                            };
                            assert_eq!(run(i),run(i+1),"{i} {seed} {n} {fuel}");
                        }
                    }
                }
            }
        }
    "#,
        true,
    );
}

#[test]
fn integer_identities_preserve_traps_and_word_width() {
    use std::fmt::Write;
    let mut module = String::from("(module\n");
    let mut calls = String::new();
    let mut i = 0;
    for (word, width) in [(true, 32), (false, 64)] {
        for (k, op) in [
            "eq", "ne", "lt_s", "lt_u", "gt_s", "gt_u", "le_s", "le_u", "ge_s", "ge_u", "add",
            "sub", "mul", "div_s", "div_u", "rem_s", "rem_u", "and", "or", "xor", "shl", "shr_s",
            "shr_u", "rotl", "rotr",
        ]
        .into_iter()
        .enumerate()
        {
            let tag = if k < 10 {
                if word { 0x46 } else { 0x51 }
            } else if word {
                0x6a - 10
            } else {
                0x7c - 10
            };
            let result = if k < 10 { 32 } else { width };
            for (left, right) in [
                (None, None),
                (Some(0), None),
                (Some(-1), None),
                (Some(1), None),
                (None, Some(0)),
                (None, Some(1)),
                (None, Some(-1)),
                (None, Some(width)),
                (None, Some(i32::MAX)),
                (Some(i32::MIN), None),
            ] {
                let arg = |n: Option<i32>| match n {
                    None => "local.get 0".into(),
                    Some(n) => format!("i{width}.const {n}"),
                };
                writeln!(module,r#"(func (export "op{i}") (param i{width}) (result i{result}) {} {} i{width}.{op})"#,arg(left),arg(right)).unwrap();
                writeln!(calls, r#"("op{i}",{},{left:?},{right:?}),"#, tag + k).unwrap();
                i += 1;
            }
        }
    }
    module.push_str(r#"(func (export "trap") (param i64) (result i64)
      i64.const 3 local.get 0 i64.div_u i64.const 0 i64.mul)
    (func (export "choose") (param i32 i32 i32) (result i32)
      local.get 0 local.get 1 local.get 2 select i32.const 0 i32.add)
    (func (export "nested-choose") (param i64 i64 i64 i32 i32 i32) (result i64)
      local.get 0 local.get 1 local.get 3 select
      local.get 1 local.get 2 local.get 4 select
      local.get 5 select)
    (func (export "choose-condition") (param i64 i64 i32 i32 i32) (result i64)
      local.get 0 local.get 1
      local.get 2 local.get 3 local.get 4 select
      select)
    (func (export "choose-cast") (param i64 i64 i32) (result i32)
      local.get 0 local.get 1 local.get 2 select i32.wrap_i64)
    (func (export "choose-method") (param i64 i64 i32) (result i64)
      local.get 0 local.get 1 local.get 2 select i64.popcnt)
    (func (export "teed") (param i64 i64) (result i64)
      local.get 0 local.get 1 local.tee 0 i64.sub local.get 0 i64.add)
    (func (export "trapping-select") (param i64) (result i64)
      i64.const 4 i64.const 3 local.get 0 i64.div_u i32.const 1 select)
    (func (export "limit") (param i64) (result i32)
      local.get 0 i64.const -9223372036854775808 i64.ge_s
      i64.const 9223372036854775807 local.get 0 i64.ge_s i32.and)
    (func (export "chain") (param i32) (result i32)
      local.get 0 i32.const 0 i32.add i32.const -1 i32.and i32.const 1 i32.mul i32.const 64 i32.rotl))"#);
    let driver = r#"use igata_guest::{binary,Instance,Limits,Trap};
    fn main(){
      let mut vm=Instance::new((),Limits::default()).unwrap();
      let cases:&[(&str,u8,Option<i32>,Option<i32>)]=&[CASES];
      for &(name,op,l,r) in cases{
        for n in [0,1,2,3,0x8000_0000,0xffff_ffff,1<<32,1<<63,u64::MAX-1,u64::MAX]{
          let arg=|v:Option<i32>|v.map_or(n,|x|x as u64);
          let expected=binary(op,arg(l),arg(r)).map(|n|vec![n]);
          assert_eq!(vm.invoke(name,&[n]),expected,"{name} {n}");
        }
      }
      assert_eq!(vm.invoke("trapping-select",&[0]),Err(Trap::IntegerDivisionByZero));
      for x in [0,1,u64::MAX,1<<63,1<<32] {
          assert_eq!(vm.invoke("limit",&[x]),Ok(vec![1]));
          assert_eq!(vm.invoke("teed",&[x,19]),Ok(vec![x]));
          for c in [0,1,1<<32,u64::MAX] {
              let expected=if c as u32==0 { 19 } else { x as u32 as u64 };
              assert_eq!(vm.invoke("choose",&[x,19,c]),Ok(vec![expected]));
          }
      }
      let a = 1 << 63;
      let b = 17;
      let c = u64::MAX;
      for left in [0, 1] {
          for right in [0, 1] {
              for outer in [0, 1] {
                  let expected = if outer != 0 {
                      if left != 0 { a } else { b }
                  } else if right != 0 {
                      b
                  } else {
                      c
                  };
                  assert_eq!(vm.invoke("nested-choose", &[a,b,c,left,right,outer]),
                             Ok(vec![expected]));
              }
          }
      }
      for flag in [0, 1, 1 << 32, u64::MAX] {
          let choose = flag as u32 != 0;
          let value = if choose { a } else { c };
          assert_eq!(vm.invoke("choose-condition", &[a,c,0,1,flag]),
                     Ok(vec![if choose { c } else { a }]));
          assert_eq!(vm.invoke("choose-condition", &[a,c,1,0,flag]),
                     Ok(vec![value]));
          assert_eq!(vm.invoke("choose-cast", &[a,c,flag]),
                     Ok(vec![u64::from(value as u32)]));
          assert_eq!(vm.invoke("choose-method", &[a,c,flag]),
                     Ok(vec![u64::from(value.count_ones())]));
      }
      assert_eq!(vm.invoke("trap",&[0]),Err(Trap::IntegerDivisionByZero));
      assert_eq!(vm.invoke("chain",&[u64::MAX]),Ok(vec![u32::MAX as u64]));
    }"#
    .replace("CASES", &calls);
    guest("identities", &module, &driver, false);
}

#[test]
fn integer_memory_reductions_extend_before_combining() {
    let mut wat = String::from("(module (memory i64 1)");
    for (i, (ty, load, width)) in [
        ("i32", "8_s", 1),
        ("i32", "16_s", 2),
        ("i32", "8_u", 1),
        ("i32", "16_u", 2),
        ("i32", "", 4),
        ("i64", "8_s", 1),
        ("i64", "16_s", 2),
        ("i64", "32_s", 4),
        ("i64", "8_u", 1),
        ("i64", "16_u", 2),
        ("i64", "32_u", 4),
        ("i64", "", 8),
    ]
    .into_iter()
    .enumerate()
    {
        for op in ["add", "sub", "mul", "and", "or", "xor"] {
            for (prefix, step) in [("", "i32.const 1"), ("slow", "local.get 3")] {
                wat.push_str(&format!(
                    r#"
                (func (export "{prefix}{op}{i}") (param {ty} i64 i32 i32) (result {ty} i64)
                  loop
                    local.get 0 local.get 1 {ty}.load{load} offset=3 {ty}.{op} local.set 0
                    local.get 1 i64.const {width} i64.add local.set 1
                    local.get 2 {step} i32.sub local.tee 2 br_if 0
                  end local.get 0 local.get 1)"#
                ));
            }
        }
    }
    wat.push(')');
    guest(
        "reductions",
        &wat,
        r#"
        use igata_guest::{Instance, Limits};
        fn main(){
            let mut vm=Instance::new((),Limits::default()).unwrap();
            for (i,v) in vm.rt.memory.iter_mut().enumerate(){ *v=(i*31+127) as u8 | 1; }
            for i in 0..12 {
                for op in ["add","sub","mul","and","or","xor"] {
                    let name=format!("{op}{i}");
                    let slow=format!("slow{name}");
                    for p in [3,65504,65530,u64::MAX-2,1<<32] {
                        for n in [0,1,2,63,64,65,130] {
                            for fuel in [0,14,32,895,896,897,920,2048] {
                                let args=[if i<5 {0xdeadc0de} else {0xabcdeffedcba9876},p,n,1];
                                vm.rt.limits.fuel=fuel;
                                let value=vm.invoke(&name,&args);
                                let left=vm.rt.limits.fuel;
                                vm.rt.limits.fuel=fuel;
                                let expected=vm.invoke(&slow,&args);
                                assert_eq!((value,left),(expected,vm.rt.limits.fuel),"{name} {args:?} {fuel}");
                            }
                        }
                    }
                }
            }
        }
    "#,
        false,
    );
}

#[test]
fn descending_loops_limit_batches_before_wrap_and_overlap() {
    let mut wat = String::from("(module (memory 1) (memory i64 1)");
    for (suffix, ptr, mem) in [("32", "i32", 0), ("64", "i64", 1)] {
        for (op, body) in [
            (
                "copy",
                format!(
                    "local.get 0 local.get 1 i32.load16_u {mem} offset=1 i32.store16 {mem} offset=3 local.get 0 {ptr}.const -2 {ptr}.add local.set 0"
                ),
            ),
            (
                "sum",
                format!(
                    "local.get 0 local.get 1 {ptr}.load16_s {mem} offset=1 {ptr}.sub local.set 0"
                ),
            ),
            (
                "fill",
                format!("local.get 1 i32.const 0xabcd i32.store16 {mem} offset=3"),
            ),
        ] {
            for (prefix, count) in [("", "i32.const 1"), ("scalar", "local.get 3")] {
                wat.push_str(&format!(r#"
                    (func (export "{prefix}{op}{suffix}") (param {ptr} {ptr} i32 i32) (result {ptr} {ptr})
                       loop {body}
                         local.get 1 {ptr}.const 2 {ptr}.sub local.set 1
                         local.get 2 {count} i32.sub local.tee 2 br_if 0
                       end local.get 0 local.get 1)"#));
            }
        }
    }
    wat.push(')');
    guest(
        "descending",
        &wat,
        r#"
    use igata_guest::{Instance,Limits};
    fn main(){
        let mut a=Instance::new((),Limits::default()).unwrap();
        let mut b=Instance::new((),Limits::default()).unwrap();
        for vm in [&mut a,&mut b] {
            for (i,v) in vm.rt.memory.iter_mut().enumerate(){*v=(i*31+127) as u8;}
            vm.rt.extra[0].memory.copy_from_slice(&vm.rt.memory);
        }
        for name in ["copy32","copy64","sum32","sum64","fill32","fill64"]{
            for (dst,src) in [(300,312),(307,310),(335,313),(0,2),(16,31),(510,65400),(65534,12),(20,u64::MAX),(1<<32,0)]{
                for n in [0,1,2,65,128,256]{
                    for fuel in [0,14,32,895,896,1025,4096]{
                        a.rt.limits.fuel=fuel;
                        b.rt.limits.fuel=fuel;
                        let args=[dst,src,n,1];
                        assert_eq!(a.invoke(name,&args),b.invoke(&format!("scalar{name}"),&args),"{name} {args:?} {fuel}");
                        assert_eq!(a.rt.limits.fuel,b.rt.limits.fuel);
                        assert!(a.rt.memory==b.rt.memory);
                        assert!(a.rt.extra[0].memory==b.rt.extra[0].memory);
                    }
                }
            }
        }
    }"#,
        false,
    );
}
