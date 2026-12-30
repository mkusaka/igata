use std::{fs, process::Command};

#[test]
fn generated_countdowns_match_all_scalar_rmw_opcodes_with_partial_fuel_and_traps() {
    let temp = std::env::temp_dir().join(format!("igata-rmw-{}", std::process::id()));
    fs::create_dir_all(&temp).unwrap();
    let input = temp.join("atomic.wat");
    let mut module = String::from("(module (memory 1 2 shared) (memory i64 1 2 shared)");
    let mut next = 0;
    for op in ["add", "sub", "and", "or", "xor", "xchg", "cmpxchg"] {
        for (kind, width) in [
            ("i32", ""),
            ("i64", ""),
            ("i32", "8"),
            ("i32", "16"),
            ("i64", "8"),
            ("i64", "16"),
            ("i64", "32"),
        ] {
            let suffix = if width.is_empty() { "" } else { "_u" };
            let replacement = if op == "cmpxchg" { "local.get 2" } else { "" };
            for (prefix, step) in [("fast", "i32.const 1"), ("slow", "local.get 4")] {
                module.push_str(&format!(
                    r#"
                    (func (export "{prefix}{next}") (param i32 {kind} {kind} i32 i32)
                          (result {kind}) (local {kind})
                      loop
                        local.get 0 local.get 1 {replacement}
                        {kind}.atomic.rmw{width}.{op}{suffix} offset=8 local.set 5
                        local.get 3 {step} i32.sub local.tee 3 br_if 0
                      end local.get 5)"#
                ));
            }
            next += 1;
        }
    }
    module.push_str(
        r#"
        (func (export "wide") (param i64 i32)
          loop local.get 0 i64.const 5 i64.atomic.rmw.add 1 drop
            local.get 1 i32.const 1 i32.sub local.tee 1 br_if 0
          end)
        (func (export "dependent") (param i32 i32)
          loop i32.const 0 local.get 0 i32.atomic.rmw.add local.set 0
            local.get 1 i32.const 1 i32.sub local.tee 1 br_if 0
          end)
        (func (export "changing") (param i32)
          loop i32.const 0 local.get 0 i32.atomic.rmw.add drop
            local.get 0 i32.const 1 i32.sub local.tee 0 br_if 0
          end))"#,
    );
    fs::write(&input, module).unwrap();
    let driver = r#"
use igata_guest::{Instance, Limits, Trap};
fn main() {
    let mut vm=Instance::new((),Limits::default()).unwrap();
    let memory=vm.rt.shared_memory(0).unwrap();
    for op in 0..49 {
        let fast=format!("fast{op}");
        let slow=format!("slow{op}");
        for n in [0,1,2,3,4,7,63,64,65,129] {
            for fuel in [0,1,8,9,10,11,37,41,575,576,577,641,1299,2000] {
                for addr in [0,1,65528] {
                    let mut call=|name:&str| {
                        memory.with_bytes(|b| b[8..16].copy_from_slice(&0xffu64.to_le_bytes()));
                        vm.rt.limits.fuel=fuel;
                        let v=vm.invoke(name,&[addr,255,41,n,1]);
                        let bytes=memory.with_bytes(|b| b[8..16].to_vec());
                        (v,bytes,vm.rt.limits.fuel)
                    };
                    assert_eq!(call(&fast),call(&slow),"{op} {addr} {n} {fuel}");
                }
            }
        }
    }
    // The first pair adds one at address + 8. Exercise two full batches
    // and a scalar tail, both on one word and on separate words.
    for name in ["fast0", "slow0"] {
        for stride in [0, 64] {
            memory.with_bytes(|bytes| bytes.fill(0));
            let gate = std::sync::Barrier::new(2);
            std::thread::scope(|scope| {
                for address in [0, stride] {
                    let mut agent = Instance::new((), Limits::default()).unwrap();
                    agent.rt = vm.rt.clone();
                    agent.rt.limits.fuel = 4096;
                    let gate = &gate;
                    scope.spawn(move || {
                        gate.wait();
                        agent.invoke(name, &[address, 1, 0, 129, 1]).unwrap();
                    });
                }
            });
            let mut expected = vec![0; 65536];
            if stride == 0 {
                expected[8..12].copy_from_slice(&258u32.to_le_bytes());
            } else {
                for offset in [8, 72] {
                    expected[offset..offset + 4].copy_from_slice(&129u32.to_le_bytes());
                }
            }
            memory.with_bytes(|bytes| assert_eq!(&*bytes, expected.as_slice()));
        }
    }
    vm.rt.limits.fuel=u64::MAX;
    vm.export_wide(0,129).unwrap();
    assert_eq!(vm.rt.extra[0].load(0x29,0,0),Ok(645));
    assert_eq!(vm.export_wide(-8,4),Err(Trap::MemoryOutOfBounds));
    assert_eq!(vm.export_wide(1,4),Err(Trap::UnalignedAtomic));
    vm.export_changing(5).unwrap();
    assert_eq!(vm.rt.load(0x28,0,0),Ok(15));
    vm.export_dependent(1,5).unwrap();
    assert_eq!(vm.rt.load(0x28,0,0),Ok(125));
    vm.rt.limits.deadline=Some(std::time::Instant::now()+std::time::Duration::from_millis(5));
    assert_eq!(vm.export_wide(0,0),Err(Trap::DeadlineExceeded));
}
"#;
    for split_crates in [1, 3] {
        let out = temp.join(format!("out{split_crates}"));
        igata::generate(
            &input,
            &out,
            &igata::Options {
                split_crates,
                split: 1,
                ..Default::default()
            },
        )
        .unwrap();
        let source = fs::read_dir(out.join("src"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("part"))
            .map(|p| fs::read_to_string(p).unwrap())
            .collect::<String>();
        assert_eq!(source.matches(".atomic_repeat(").count(), 50);
        fs::write(out.join("src/main.rs"), driver).unwrap();
        assert!(
            Command::new(env!("CARGO"))
                .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
                .arg(out.join("Cargo.toml"))
                .status()
                .unwrap()
                .success()
        );
    }
    fs::remove_dir_all(temp).unwrap();
}

#[test]
#[ignore = "release timing of paired generated guest loops"]
fn generated_shared_rmw_cost() {
    let temp = std::env::temp_dir().join(format!("igata-rmw-time-{}", std::process::id()));
    fs::create_dir_all(&temp).unwrap();
    let input = temp.join("bench.wat");
    let out = temp.join("out");
    fs::write(
        &input,
        r#"(module
        (memory 1 1 shared)
        (func (export "fast") (param i32 i32 i32)
          loop local.get 2 i32.const 1 i32.atomic.rmw.add drop
            local.get 0 i32.const 1 i32.sub local.tee 0 br_if 0 end)
        (func (export "scalar") (param i32 i32 i32)
          loop local.get 2 i32.const 1 i32.atomic.rmw.add drop
            local.get 0 local.get 1 i32.sub local.tee 0 br_if 0 end))"#,
    )
    .unwrap();
    igata::compile(&input, &out).unwrap();
    let source = fs::read_to_string(out.join("src/part0.rs")).unwrap();
    assert_eq!(source.matches(".atomic_repeat(").count(), 1);
    fs::write(
        out.join("src/main.rs"),
        include_str!("fixtures/atomic_bench.in"),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args([
                "run",
                "--release",
                "--quiet",
                "--offline",
                "--manifest-path"
            ])
            .arg(out.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(temp).unwrap();
}
