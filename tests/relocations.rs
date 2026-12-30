use std::{fs, process::Command};

#[test]
fn ordered_relocations_keep_fuel_and_partial_stores() {
    let root = std::env::temp_dir().join(format!("igata-relocations-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let input = root.join("guest.wat");
    let guest = root.join("guest");
    let mut stores = String::new();
    for i in 0..160 {
        let source = if i % 2 == 0 {
            format!("global.get 1 i32.const {i} i32.add")
        } else {
            "local.get 0".to_owned()
        };
        stores.push_str(&format!(
            "global.get 0 i32.const {} i32.add {source} i32.store\n",
            4 * i + 4
        ));
    }
    let updates = "global.get 1 i32.const 1 i32.add global.set 1\n".repeat(200);
    let tees = "local.get 0 global.get 1 i32.const 2 i32.add local.tee 0 i32.store\n".repeat(128);
    fs::write(
        &input,
        format!(
            r#"(module
        (memory 1)
        (global (mut i32) (i32.const -4))
        (global (mut i32) (i32.const -1))
        (func (export "increment") (result i32) {updates} global.get 1)
        (func (export "tee") (param i32) (result i32) {tees} local.get 0)
        (func (export "apply") (param i32) {stores})
    )"#
        ),
    )
    .unwrap();
    igata::compile(&input, &guest).unwrap();
    let code = fs::read_to_string(guest.join("src/part0.rs")).unwrap();
    assert!(code.contains("for &(base,dst,src,add,tee)"));
    assert!(code.contains("for &(src,add,dst)"));
    fs::write(
        guest.join("src/main.rs"),
        r#"
use igata_guest::{Instance, Limits, Trap};
fn main() {
    let mut vm=Instance::new((),Limits::default()).unwrap();
    let fuel=vm.rt.limits.fuel;
    vm.invoke("apply",&[42]).unwrap();
    assert_eq!(fuel-vm.rt.limits.fuel,961);
    for i in 0..160usize {
        let expected=if i%2==0 {(i as u32).wrapping_sub(1)} else {42};
        assert_eq!(&vm.rt.memory[4*i..4*i+4],&expected.to_le_bytes());
    }
    vm.rt.globals[0]=65524;
    assert_eq!(vm.invoke("apply",&[77]),Err(Trap::MemoryOutOfBounds));
    assert_eq!(&vm.rt.memory[65528..],&[255,255,255,255,77,0,0,0]);
    assert_eq!(vm.invoke("increment",&[]),Ok(vec![199]));
    assert_eq!(vm.invoke("tee",&[4000]),Ok(vec![201]));
    assert_eq!(&vm.rt.memory[4000..4004],&201u32.to_le_bytes());
    assert_eq!(&vm.rt.memory[201..205],&201u32.to_le_bytes());
    let mut low=Instance::new((),Limits{fuel:384,..Limits::default()}).unwrap();
    assert_eq!(low.invoke("apply",&[22]),Err(Trap::FuelExhausted));
    assert_eq!(&low.rt.memory[252..260],&[22,0,0,0,0,0,0,0]);
}
"#,
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(guest.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(guest.join("target"))
        .status()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(status.success());
}

#[test]
fn repeated_memory64_stores_keep_the_high_address_bits() {
    let root = std::env::temp_dir().join(format!("igata-relocations64-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let input = root.join("guest.wat");
    let guest = root.join("guest");
    let stores = "local.get 0 local.get 1 i32.store\n".repeat(257);
    fs::write(
        &input,
        format!(
            r#"(module
                (memory i64 1)
                (func (export "apply") (param i64 i32) {stores}))"#
        ),
    )
    .unwrap();
    igata::compile(&input, &guest).unwrap();
    fs::write(
        guest.join("src/main.rs"),
        r#"
use igata_guest::{Instance, Limits, Trap};
fn main() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    vm.invoke("apply", &[4, 42]).unwrap();
    assert_eq!(&vm.rt.memory[4..8], &42u32.to_le_bytes());
    assert_eq!(vm.invoke("apply", &[0x1_0000_0004, 77]), Err(Trap::MemoryOutOfBounds));
    assert_eq!(&vm.rt.memory[4..8], &42u32.to_le_bytes());
}
"#,
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(guest.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(guest.join("target"))
        .status()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(status.success());
}

#[test]
fn shared_global_updates_keep_entity_guards() {
    let root = std::env::temp_dir().join(format!("igata-shared-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let input = root.join("guest.wat");
    let guest = root.join("guest");
    let updates = "global.get 0 i32.const 1 i32.add global.set 0\n".repeat(200);
    fs::write(
        &input,
        format!(
            r#"(module
                (global (shared mut i32) (i32.const 0))
                (func (export "apply") {updates}))"#
        ),
    )
    .unwrap();
    igata::compile(&input, &guest).unwrap();
    let code = fs::read_to_string(guest.join("src/part0.rs")).unwrap();
    assert!(!code.contains("for &(src,add,dst)"));
    assert!(code.contains("rt.entities(false,"));
    fs::remove_dir_all(root).unwrap();
}
