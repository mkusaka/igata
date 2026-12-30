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

#[test]
fn opaque_fields_preserve_bits_and_require_non_null_values() {
    execute(
        "frozen-opaque",
        r#"(module
        (type $src freezable (struct (field (mut i31ref)) (field (mut funcref)) (field externref)))
        (type $dst (freeze $src) (struct (field (ref i31)) (field (ref func)) (field externref)))
        (type $f (func (result i32)))
        (func $answer (type $f) i32.const 19)
        (elem declare func $answer)
        (func (export "run") (param i32) (result i32) (local $o (ref $dst))
            local.get 0 if (result i31ref) i32.const 23 ref.i31 else ref.null i31 end
            ref.func $answer ref.null extern struct.new $src ref.freeze $dst $src
            local.tee $o struct.get $dst 0 i31.get_u
            local.get $o struct.get $dst 1 ref.cast (ref $f) call_ref $f i32.add))"#,
        "let mut vm=vm.unwrap();assert_eq!(vm.export_run(0), Err(igata_guest::Trap::NullReference));assert_eq!(vm.export_run(1), Ok(42));",
    );
}

#[test]
fn phased_roots_freeze_one_graph_and_preserve_identity() {
    execute(
        "frozen-roots",
        r#"(module
      (type $builder freezable (struct (field (mut i32))))
      (type $finished (freeze $builder) (struct (field i32)))
      (global $a (mut (ref null $builder)) freezable (ref.null $builder))
      (global $b (mut (ref null $builder)) freezable (ref.null $builder))
      (global $x (ref $finished) (freeze $a) (phase 1))
      (global $y (ref $finished) (freeze $b) (phase 1))
      (func $setup i32.const 42 struct.new $builder global.set $a global.get $a global.set $b)
      (func $run (export "run") (phase 1) (result i32)
        global.get $x global.get $y ref.eq
        if (result i32) global.get $y struct.get $finished 0 else unreachable end)
      (start $setup (phase 0)))"#,
        "assert_eq!(vm.unwrap().export_run(),Ok(42));",
    );
}

#[test]
fn frozen_descriptor_shares_the_ordinary_graph_edge() {
    execute(
        "freeze-descriptor",
        r#"(module
 (rec (type $src freezable (descriptor $meta) (struct (field (mut (ref $meta)))))
      (type $meta freezable (describes $src) (struct (field (mut i32)))))
 (rec (type $dst (freeze $src) (descriptor $fmeta) (struct (field (ref $fmeta))))
      (type $fmeta (freeze $meta) (describes $dst) (struct (field i32))))
 (func (export "value") (result i32) (local $m (ref (exact $meta))) (local $obj (ref $dst))
    i32.const 41 struct.new $meta local.tee $m local.get $m struct.new_desc $src
    ref.freeze $dst $src local.tee $obj ref.get_desc $dst
    local.get $obj struct.get $dst 0 ref.eq
    local.get $obj ref.get_desc $dst struct.get $fmeta 0 i32.add))"#,
        "assert_eq!(vm.unwrap().export_value(), Ok(42));",
    );
}

#[test]
fn shared_frozen_graph_keeps_namespace_and_retires_aliases() {
    execute(
        "freeze-shared",
        r#"(module
 (type $src freezable (shared (array (mut i32))))
 (type $dst (freeze $src) (shared (array i32)))
 (type $wrap freezable (shared (struct (field (mut (ref $src))))))
 (type $seal (freeze $wrap) (shared (struct (field (ref $dst)))))
 (global $alias (mut (ref null $src)) (ref.null $src))
 (func (export "value") (result i32) (local $a (ref $src))
    i32.const 41 i32.const 42 array.new_fixed $src 2 local.tee $a global.set $alias
    local.get $a struct.new $wrap ref.freeze $seal $wrap struct.get $seal 0
    i32.const 1 array.get $dst)
 (func (export "old") (result i32) global.get $alias i32.const 0 array.get $src))"#,
        "let mut vm=vm.unwrap();assert_eq!(vm.export_value(), Ok(42));assert!(vm.export_old().is_err());",
    );
}

#[test]
fn dynamic_entries_check_frozen_roots_and_later_function_phases() {
    let source = include_str!("guests/environment_phase.wat");
    for (label, addr, len) in [("early-frozen", 16, 8), ("early-bound-call", 48, 4)] {
        let start = source.replace(
            "(func $init (phase 0)",
            &format!("(func $init (phase 0) i32.const {addr} i32.const {len} call $run drop"),
        );
        execute(
            label,
            &start,
            "assert!(matches!(vm,Err(igata_guest::Trap::Unreachable)));",
        );
    }
}

#[test]
fn phased_environments_cannot_capture_private_helpers() {
    let dir = Temp::new("private-phase");
    let path = dir.0.join("private.wat");
    let source = include_str!("guests/environment_phase.wat");
    for bad in [
        source.replace("(global $g 1)", "(global $g 3)"),
        source.replace("(func $future)", "(func 7)"),
        source.replace(
            "global.atomic.get seqcst $f struct.get $snapshot 0",
            "ref.null $snapshot global.atomic.set seqcst $f i32.const 0",
        ),
    ] {
        fs::write(&path, bad).unwrap();
        assert!(igata::compile(&path, &dir.0.join("out")).is_err());
    }
}
