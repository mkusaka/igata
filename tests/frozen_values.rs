use std::{fs, path::PathBuf, process::Command};
struct Temp(PathBuf);
impl Temp {
    fn new(label: &str) -> Self {
        let p = std::env::temp_dir().join(format!("igata-{label}-{}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn execute(label: &str, source: &str, assertion: &str) {
    let root = Temp::new(label);
    let p = root.0.join("phases.wat");
    fs::write(&p, source).unwrap();
    let dir = root.0.join("out");
    igata::compile(&p, &dir).unwrap();
    fs::write(
        dir.join("src/main.rs"),
        format!(
            r#"use igata_guest::{{Instance,Limits}};
        fn main() {{ let vm=Instance::new((),Limits::default()); {assertion} }}"#
        ),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--quiet", "--offline", "-j1"])
            .current_dir(dir)
            .status()
            .unwrap()
            .success()
    );
}

const PHASES: &str = r#"(module
    (type $signature (func (result i32)))
    (table $dispatch 1 funcref)
    (elem (i32.const 0) func $late)
    (global $counter (mut i32) (i32.const 1))
    (func $late (phase 2) (type $signature) (local $n i32)
      (local.set $n (i32.const 41)) (i32.add (global.get $counter) (local.get $n)))
    (func $call (result i32) i32.const 0 return_call_indirect (type $signature))
    (func $init (phase 2) (global.set $counter (call $call)))
    (func $after (phase 3) (export "after") (result i32) ref.func $late call_ref $signature)
    (export "count" (global $counter))
    (start $init (phase 2)))"#;

#[test]
fn phased_indirect_entry_checks_the_active_phase() {
    execute(
        "phase-table",
        PHASES,
        "assert_eq!(vm.unwrap().export_after(),Ok(83));",
    );
    let early = PHASES.replace("$init (phase 2)", "$init (phase 1)");
    execute(
        "early-table",
        &early,
        "assert!(matches!(vm,Err(igata_guest::Trap::Unreachable)));",
    );
}

#[test]
fn reject_exports_of_retired_source_globals() {
    let root = Temp::new("frozen-export");
    let p = root.0.join("bad.wat");
    fs::write(
        &p,
        include_str!("guests/phases.wat").replace(
            "(start $first",
            r#"(export "source" (global $g)) (start $first"#,
        ),
    )
    .unwrap();
    assert!(igata::compile(&p, &root.0.join("out")).is_err());
}

#[test]
fn element_segments_cannot_select_generated_helpers() {
    let root = Temp::new("phase-index");
    let path = root.0.join("bad.wat");
    for bad in ["func 4", "func 0x4", "funcref (ref.func 4)"] {
        fs::write(&path, PHASES.replace("func $late)", &format!("{bad})"))).unwrap();
        assert!(igata::compile(&path, &root.0.join("out")).is_err());
    }
}
