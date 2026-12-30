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
    // Fused tee chains emit fewer Rust bytes per addition. Keep both halves
    // well above the package split threshold even after simplification.
    let adds = "local.get 1 local.get 0 i32.add local.set 1\n".repeat(6200);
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
            assert_eq!(vm.export_work(3),Ok(37201));
            assert_eq!(vm.export_work(-1),Ok(-12399));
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

#[test]
fn direct_helpers_share_aliases_and_prioritize_profiled_targets() {
    use std::fmt::Write;
    let dir = std::env::temp_dir().join(format!("igata-shard-budget-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("leaf.wat");
    let mut wat = String::from(
        r#"(module
        (func (export "original") (param i32) (result i32) local.get 0)
        (func $alias (param i32) (result i32) local.get 0)"#,
    );
    for i in 0..258 {
        writeln!(wat, "(func $f{i} (result i32) i32.const {i})").unwrap();
    }
    wat.push_str(r#"(func (export "sum") (param i32) (result i32) local.get 0 call $alias "#);
    for i in 0..258 {
        writeln!(wat, "call $f{i} i32.add").unwrap();
    }
    wat.push_str("))");
    fs::write(&input, wat).unwrap();
    let opts = igata::Options {
        jobs: 4,
        split_crates: 4,
        split: 24,
        hot_funcs: vec![259],
        ..Default::default()
    };
    let out = dir.join("guest");
    igata::generate(&input, &out, &opts).unwrap();
    let support = fs::read_to_string(out.join("src/support.rs")).unwrap();
    assert_eq!(support.matches("pub fn leaf").count(), 256);
    assert!(support.contains("pub fn leaf0("));
    assert!(!support.contains("pub fn leaf1("));
    assert!(!support.contains("pub fn leaf258("));
    assert!(support.contains("pub fn leaf259("));
    fs::write(
        out.join("src/main.rs"),
        r#"
        use igata_guest::{Instance,Limits,Trap};
        fn main() {
            let mut vm=Instance::new((),Limits::default()).unwrap();
            assert_eq!(vm.export_original(-7),Ok(-7));
            assert_eq!(vm.export_sum(17),Ok(17+257*258/2));
            vm.rt.limits.max_call_depth=0;
            assert_eq!(vm.export_sum(1),Err(Trap::StackOverflow));
        }
    "#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
            .arg(out.join("Cargo.toml"))
            .env("CARGO_PROFILE_DEV_DEBUG", "0")
            .status()
            .unwrap()
            .success()
    );
    for (profile, counts) in [("size", false), ("fast-build", false), ("balanced", true)] {
        let options = igata::Options {
            split_crates: 4,
            profile: profile.into(),
            profile_funcs: counts,
            ..Default::default()
        };
        igata::generate(&input, &out, &options).unwrap();
        assert!(
            !fs::read_to_string(out.join("src/support.rs"))
                .unwrap()
                .contains("pub fn leaf")
        );
    }
    fs::remove_dir_all(dir).unwrap();
}
