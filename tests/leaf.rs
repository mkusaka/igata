use std::{fs, process::Command};

#[test]
fn leaf_budgets_frame_bounds_and_duplicate_targets() {
    let dir = std::env::temp_dir().join(format!("igata-leaf-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("leaf.wat");
    fs::write(
        &input,
        r#"(module
        (func $a (export "leaf") (param i32 i32) (result i32)
            local.get 0 local.get 1 i32.xor i32.const 13 i32.rotl)
        (func $b (param i32 i32) (result i32)
            local.get 0 local.get 1 i32.xor i32.const 13 i32.rotl)
        (func (export "call") (param i32 i32) (result i32)
            local.get 0 local.get 1 call $b)
        (func $tuple (param i32 i64) (result i64 i32)
            local.get 1 local.get 0)
        (func (export "pair") (param i32 i64) (result i64 i32)
            local.get 0 local.get 1 call $tuple)
        (func $empty)
        (func (export "empty") call $empty))"#,
    )
    .unwrap();
    let out = dir.join("guest");
    igata::compile(&input, &out).unwrap();
    let source = fs::read_to_string(out.join("src/part0.rs")).unwrap();
    assert!(source.contains("leaf0(&mut tmp)") && !source.contains("fn leaf1("));
    fs::write(
        out.join("src/main.rs"),
        r#"
    use igata_guest::{Instance,Limits,Trap};
    fn main(){
        let mut vm=Instance::new((),Limits::default()).unwrap();
        let expected=(1i32^42).rotate_left(13);
        for fuel in 0..=11 {
            vm.rt.limits.fuel=fuel;
            let result=vm.export_call(1,42);
            assert_eq!(result,if fuel>=10 {Ok(expected)}else{Err(Trap::FuelExhausted)});
            let remaining=match fuel {0..=2=>fuel,3..=7=>fuel-3,_=>fuel.saturating_sub(10)};
            assert_eq!(vm.rt.limits.fuel,remaining,"initial fuel {fuel}");
        }
        vm.rt.limits.fuel=100;
        vm.rt.limits.max_call_depth=0;
        assert_eq!(vm.export_leaf(1,42),Ok(expected));
        assert_eq!(vm.export_call(1,42),Err(Trap::StackOverflow));
        vm.rt.limits.max_call_depth=1;
        vm.rt.limits.max_stack_values=5;
        assert_eq!(vm.export_call(1,42),Err(Trap::StackOverflow));
        vm.rt.limits.max_stack_values=6;
        assert_eq!(vm.export_call(1,42),Ok(expected));
        assert_eq!(vm.invoke("pair",&[123,u64::MAX]).unwrap(),[u64::MAX,123]);
        assert_eq!(vm.export_empty(),Ok(()));
    }"#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "-j1", "--quiet", "--manifest-path"])
            .arg(out.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(out.join("target"))
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn inline_checkpoints_match_dispatch_for_effects_depth_and_batches() {
    let dir = std::env::temp_dir().join(format!("igata-checkpoints-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("guest.wat");
    fs::write(
        &input,
        r#"(module
        (memory 1)
        (func $noop)
        (func $inc (param i32) (result i32) local.get 0 i32.const 1 i32.add)
        (func (export "write")
            i32.const 0 i32.const 1 i32.store8 call $noop
            i32.const 1 i32.const 2 i32.store8)
        (func (export "count") (param i32) (result i32) (local i32)
            loop
                call $noop local.get 1 call $inc call $inc local.set 1
                local.get 0 i32.const 1 i32.sub local.tee 0 br_if 0
            end local.get 1))"#,
    )
    .unwrap();
    let mut expected: Option<String> = None;
    for (profile_funcs, split_crates) in [(true, 1), (false, 1), (false, 4)] {
        let out = dir.join(format!("guest-{profile_funcs}-{split_crates}"));
        igata::generate(
            &input,
            &out,
            &igata::Options {
                profile_funcs,
                split_crates,
                split: 1,
                ..Default::default()
            },
        )
        .unwrap();
        fs::write(
            out.join("src/main.rs"),
            r#"
        use igata_guest::{Instance,Limits,Trap};
        fn main() {
            let mut vm=Instance::new((),Limits::default()).unwrap();
            for depth in [0,1] {
                vm.rt.limits.max_call_depth=depth;
                for fuel in 0..=10 {
                    vm.rt.limits.fuel=fuel;
                    vm.rt.memory[..2].fill(0);
                    let result=vm.export_write();
                    let bytes=&vm.rt.memory[..2];
                    if depth==1 && fuel==4 {
                        assert_eq!(result,Err(Trap::FuelExhausted));
                        assert_eq!(bytes,[1,0]);
                        assert_eq!(vm.rt.limits.fuel,0);
                    }
                    println!("write {depth} {fuel} {result:?} {} {bytes:?}",vm.rt.limits.fuel);
                }
                for stack in [4,5,6,16] {
                    vm.rt.limits.max_stack_values=stack;
                    for fuel in 0..=1500 {
                        vm.rt.limits.fuel=fuel;
                        let result=vm.export_count(65);
                        println!("count {depth} {stack} {fuel} {result:?} {}",vm.rt.limits.fuel);
                    }
                }
            }
        }"#,
        )
        .unwrap();
        let run = Command::new(env!("CARGO"))
            .args(["run", "--offline", "-j1", "--quiet", "--manifest-path"])
            .arg(out.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(out.join("target"))
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        let actual = String::from_utf8(run.stdout).unwrap();
        if let Some(reference) = &expected {
            for (a, b) in actual.lines().zip(reference.lines()) {
                assert_eq!(a, b, "split {split_crates}");
            }
            assert_eq!(actual.len(), reference.len());
        } else {
            expected = Some(actual);
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
