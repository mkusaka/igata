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
    let source = fs::read_to_string(out.join("src/part0.rs")).unwrap();
    assert!(!source.contains("Step::Tail(0,"));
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
