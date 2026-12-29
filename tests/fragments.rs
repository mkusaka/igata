//! Stress source fragments on straight-line code, cross-fragment branches,
//! call resumption and tagged exceptions in the same generated guest.
use std::{fs, process::Command};

#[test]
fn split_guest_control_flow() {
    let root = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("igata-fragments-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let module = root.join("guest.wat");
    let guest = root.join("guest");
    let work = "local.get 1 i32.const 1 i32.add local.set 1\n".repeat(130);
    let wat = format!(
        r#"(module
        (tag $oops (param i32))
        (global $one (mut i32) (i32.const 1))
        (func $increment (param i32) (result i32)
            local.get 0 global.get $one i32.add)
        (func (export "count") (param i32) (result i32) (local i32)
            block $done
              loop $next
                local.get 0 i32.eqz br_if $done
                {work}
                local.get 1 call $increment local.set 1
                {work}
                local.get 0 i32.const 1 i32.sub local.set 0 br $next
              end
            end
            local.get 1)
        (func (export "catch") (param i32) (result i32) (local i32)
            block $handler (result i32)
              try_table (catch $oops $handler)
                {work}
                local.get 1 throw $oops
              end
              i32.const -1
            end
            local.set 1
            {work}
            local.get 1))"#
    );
    fs::write(&module, wat).unwrap();
    igata::compile(&module, &guest).unwrap();
    let body = fs::read_to_string(guest.join("src/part0.rs")).unwrap();
    assert!(body.matches("fn fragment_").count() >= 4);
    fs::write(
        guest.join("src/main.rs"),
        r#"
use igata_guest::{Instance, Limits, Trap};
fn main() {
    let mut vm=Instance::new((),Limits::default()).unwrap();
    assert_eq!(vm.export_count(0).unwrap(),0);
    assert_eq!(vm.export_count(5).unwrap(),1305);
    assert_eq!(vm.export_catch(0).unwrap(),260);
    let mut low=Instance::new((),Limits{fuel:500,..Limits::default()}).unwrap();
    assert_eq!(low.export_count(1),Err(Trap::FuelExhausted));
}
"#,
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(guest.join("Cargo.toml"))
        .status()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(status.success());
}
