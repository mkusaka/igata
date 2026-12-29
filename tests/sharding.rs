//! A single Wasm body large enough to span separate generated Cargo packages.
use std::{fs, process::Command};

#[test]
fn oversized_function_distributes_blocks_and_resumes_after_calls() {
    let root = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("igata-shard-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = root.join("work.wat");
    let output = root.join("work");
    let adds = "local.get 1 local.get 0 i32.add local.set 1\n".repeat(2800);
    fs::write(
        &source,
        format!(
            r#"(module
      (func $step (param i32) (result i32) local.get 0 i32.const 1 i32.add)
      (func (export "work") (param i32) (result i32) (local i32)
        block $early
          local.get 0 i32.eqz br_if $early
          {adds}
          local.get 1 call $step local.set 1
          {adds}
        end
        local.get 1))"#
        ),
    )
    .unwrap();
    let gen_opts = igata::Options {
        split_crates: 2,
        jobs: 1,
        ..Default::default()
    };
    igata::generate(&source, &output, &gen_opts).unwrap();
    let lib = fs::read_to_string(output.join("src/lib.rs")).unwrap();
    assert!(lib.contains("blocks_1_1::fragment_"));
    for i in 0..2 {
        let package = fs::read_to_string(output.join(format!("src/group{i}.rs"))).unwrap();
        assert!(
            package
                .lines()
                .filter_map(|l| l.strip_prefix("include!(\"")?.strip_suffix("\");"))
                .any(|file| {
                    fs::read_to_string(output.join("src").join(file))
                        .unwrap()
                        .contains("pub mod blocks_1_")
                })
        );
    }
    fs::write(
        output.join("src/main.rs"),
        r#"
        use igata_guest::{Instance, Limits, Trap};
        fn main(){
            let mut vm=Instance::new((),Limits::default()).unwrap();
            assert_eq!(vm.export_work(0),Ok(0));
            assert_eq!(vm.export_work(3),Ok(16801));
            assert_eq!(vm.export_work(-1),Ok(-5599));
            let mut limited=Instance::new((),Limits{fuel:15000,..Default::default()}).unwrap();
            assert_eq!(limited.export_work(2),Err(Trap::FuelExhausted));
        }
    "#,
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
        .arg(output.join("Cargo.toml"))
        .env("CARGO_PROFILE_DEV_DEBUG", "0")
        .env("CARGO_INCREMENTAL", "0")
        .status()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(status.success());
}
