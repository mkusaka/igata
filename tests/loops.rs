use std::{fs, process::Command};

#[test]
fn counted_loops_preserve_scalar_results_traps_and_unspent_fuel() {
    let dir = std::env::temp_dir().join(format!("igata-counted-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("counted.wat");
    let mut module = String::from(
        r#"(module
        (func $rot (param i32 i32) (result i32)
            local.get 0 local.get 1 i32.xor i32.const 13 i32.rotl)
        (func $inc (param i32) (result i32)
            local.get 0 i32.const 1 i32.add)
        (func (export "trap") (param i32) (result i32)
            loop
                i32.const 1 local.get 0 i32.const 2 i32.sub i32.div_u drop
                local.get 0 i32.const 1 i32.sub local.tee 0 br_if 0
            end local.get 0)
        (func (export "choose") (param f64 f64 i32) (result f64)
            loop
                local.get 0 local.get 1 local.get 2 i32.const 1 i32.and select local.set 0
                local.get 2 i32.const 1 i32.sub local.tee 2 br_if 0
            end local.get 0)
        (func (export "float") (param f64 i32) (result f64)
            loop
                local.get 0 f64.const 0.5 f64.add local.set 0
                local.get 1 i32.const 1 i32.sub local.tee 1 br_if 0
            end local.get 0)
        (func (export "reset") (param i32) (result i32)
            loop
                i32.const 1 local.set 0
                local.get 0 i32.const 1 i32.sub local.tee 0 br_if 0
            end local.get 0)"#,
    );
    // Each pair executes the same number of Wasm instructions. Reading
    // the step from an argument forces the ordinary checkpoint path.
    for (name, op, step, body) in [
        ("add", "i32.add", -1, "i32.add"),
        ("sub", "i32.sub", 1, "call $rot call $inc"),
    ] {
        for (suffix, delta) in [
            ("", format!("i32.const {step}")),
            ("_scalar", "local.get 2".into()),
        ] {
            module.push_str(&format!(
                r#"
            (func (export "{name}{suffix}") (param i32 i32 i32) (result i32)
                loop
                    local.get 0 local.get 1 {body} local.set 0
                    local.get 1 {delta} {op} local.tee 1 br_if 0
                end local.get 0)"#
            ));
        }
    }
    module.push(')');
    fs::write(&input, module).unwrap();
    let driver = r#"
        use igata_guest::{Instance,Limits,Trap};
        fn main(){
            let mut vm=Instance::new((),Limits::default()).unwrap();
            for (name, delta) in [("add",u32::MAX),("sub",1)]{
                let scalar=format!("{name}_scalar");
                for n in [0,1,2,63,64,65,127,128,129,257,0x8000_0000,0xffff_ffff] {
                    for fuel in (0..=1600).chain([8192]){
                        let mut invoke=|method|{
                            vm.rt.limits.fuel=fuel;
                            let value=vm.invoke(method,&[0x8fa01233,n,delta as u64]);
                            (value,vm.rt.limits.fuel)
                        };
                        assert_eq!(invoke(name),invoke(&scalar),"{name} {n} {fuel}");
                    }
                }
            }
            // Starting with zero means 2^32 trips under wrapping subtraction.
            vm.rt.limits.fuel=u64::MAX;
            vm.rt.limits.deadline=Some(std::time::Instant::now()+std::time::Duration::from_millis(10));
            assert_eq!(vm.export_add(1,0,-1),Err(Trap::DeadlineExceeded));
            vm.rt.limits.deadline=None;
            assert_eq!(vm.export_add(-1,1,-1),Ok(0));
            assert_eq!(vm.export_float(-0.5,130),Ok(64.5));
            for bits in [0x8000_0000_0000_0000,0x7ff8_0123_4567_89ab] {
                assert_eq!(vm.invoke("choose",&[1.0f64.to_bits(),bits,129]),Ok(vec![bits]));
            }
            assert_eq!(vm.export_trap(128),Err(Trap::IntegerDivisionByZero));
            assert_eq!(vm.export_reset(99),Ok(0));
            for (stack,depth) in [(5,512),(6,512),(64,0),(64,1)]{
                vm.rt.limits.max_stack_values=stack;
                vm.rt.limits.max_call_depth=depth;
                for fuel in 0..=100{
                    vm.rt.limits.fuel=fuel;
                    let value=vm.export_sub(1,70,1);
                    let left=vm.rt.limits.fuel;
                    vm.rt.limits.fuel=fuel;
                    assert_eq!(value,vm.export_sub_scalar(1,70,1));
                    assert_eq!(left,vm.rt.limits.fuel);
                }
            }
        }"#;
    for split_crates in [1, 4] {
        let out = dir.join(format!("guest-{split_crates}"));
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
            .map(|file| file.unwrap().path())
            .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("part"))
            .map(|path| fs::read_to_string(path).unwrap())
            .collect::<String>();
        assert_eq!(source.matches("const PER_ITER").count(), 3);
        if split_crates > 1 {
            let support = fs::read_to_string(out.join("src/support.rs")).unwrap();
            assert_eq!(support.matches("pub fn leaf").count(), 2);
        }
        fs::write(out.join("src/main.rs"), driver).unwrap();
        assert!(
            Command::new(env!("CARGO"))
                .args(["run", "--offline", "-j1", "--quiet", "--manifest-path"])
                .arg(out.join("Cargo.toml"))
                .status()
                .unwrap()
                .success()
        );
    }
    fs::remove_dir_all(dir).unwrap();
}
