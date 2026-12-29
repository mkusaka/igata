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
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}
