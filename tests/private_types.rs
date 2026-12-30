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

#[test]
fn private_recursive_dependencies_keep_local_indices() {
    let root = Temp::new("type-private");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module
      (rec (type $root (struct (field (ref null $list))))
           (type $list (array (ref null $edge)))
           (type $edge (struct (field (ref null $root)))))
      (type $unused (array i32))
      (export "r" (type $root)))"#
            .into(),
    );
    for binary in [false, true] {
        let path = root.0.join("in.wasm");
        if binary {
            // Import #0 references two private types. The local structure
            // and function type are #1 and #2 in the original module.
            let mut bytes = b"\0asm\x01\0\0\0".to_vec();
            for (id, part) in [
                (2, &[1, 1, b'p', 1, b'r', 5, 0, 0x6b][..]),
                (1, &[2, 0x5f, 2, 0x7f, 0, 0x7f, 0, 0x60, 0, 1, 0x7f]),
                (3, &[1, 2]),
                (7, &[1, 3, b'r', b'u', b'n', 0, 0]),
                (
                    10,
                    &[
                        1, 22, 0, 0xfb, 1, 0, 0xfb, 2, 0, 0, 0xd1, 0x41, 0, 0x41, 41, 0xfb, 0, 1,
                        0xfb, 2, 1, 1, 0x6a, 0xb,
                    ],
                ),
            ] {
                bytes.extend([id, part.len() as u8]);
                bytes.extend(part);
            }
            opts.binary_draft = "type-imports".into();
            fs::write(&path, bytes).unwrap();
        } else {
            fs::write(
                &path,
                r#"(module (import "p" "r" (type $r (sub struct)))
              (type $list (struct (field i32) (field i32)))
              (type $fn (func (result i32)))
              (func (export "run") (type 2)
                struct.new_default 0 struct.get 0 0 ref.is_null
                i32.const 0 i32.const 41 struct.new 1 struct.get 1 1 i32.add))"#,
            )
            .unwrap();
        }
        execute(&root, &opts, binary);
    }
}
fn execute(root: &Temp, opts: &igata::Options, binary: bool) {
    let path = root.0.join("in.wasm");
    let out = root.0.join(if binary { "bin" } else { "text" });
    igata::generate(&path, &out, opts).unwrap();
    fs::write(out.join("src/main.rs"),"use igata_guest::{Instance,Limits};fn main(){let mut m=Instance::new((),Limits::default()).unwrap();assert_eq!(m.export_run(),Ok(42));}").unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1"])
            .current_dir(out)
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn imported_continuation_resumes_a_provider_signature() {
    let root = Temp::new("type-cont");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module
          (type $entry (func (result i32)))
          (type $k (cont $entry))
          (export "k" (type $k))
          (export "f" (type $entry)))"#
            .into(),
    );
    let path = root.0.join("in.wasm");
    let client = r#"(module (import "p" "k" (type $k (sub cont)))
               (import "p" "f" (type $f (sub func)))
               (func $start (type $f) i32.const 42)
               (elem declare func $start)
               (func (export "run") (type $f)
                   ref.func $start cont.new $k resume $k))"#;
    for invalid in ["func", "any", "eq"] {
        fs::write(&path, client.replace("sub cont", &format!("sub {invalid}"))).unwrap();
        let e = igata::generate(&path, &root.0.join("bad"), &opts).unwrap_err();
        assert!(e.contains("import bound"), "{e}");
    }
    fs::write(&path, client).unwrap();
    execute(&root, &opts, false);
    let mut provider = b"\0asm\x01\0\0\0".to_vec();
    provider.extend([1, 7, 2, 0x60, 0, 1, 0x7f, 0x5d, 0]);
    provider.extend([7, 9, 2, 1, b'k', 5, 1, 1, b'f', 5, 0]);
    opts.type_providers
        .insert("p".into(), igata::type_provider(&provider).unwrap());
    let mut bytes = b"\0asm\x01\0\0\0".to_vec();
    for (id, part) in [
        (
            2,
            &[
                2, 1, b'p', 1, b'k', 5, 0, 0x68, 1, b'p', 1, b'f', 5, 0, 0x70,
            ][..],
        ),
        (3, &[2, 1, 1]),
        (7, &[1, 3, b'r', b'u', b'n', 0, 1]),
        (9, &[1, 3, 0, 1, 0]),
        (
            10,
            &[2, 4, 0, 65, 42, 11, 9, 0, 210, 0, 224, 0, 227, 0, 0, 11],
        ),
    ] {
        bytes.extend([id, part.len() as u8]);
        bytes.extend(part);
    }
    opts.binary_draft = "type-imports".into();
    fs::write(&path, bytes).unwrap();
    execute(&root, &opts, true);
}

#[test]
fn private_continuation_relocates_local_types() {
    let root = Temp::new("private-cont");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module
      (type $start (func))
      (type $k (cont $start))
      (type $r (struct (field (ref null $k))))
      (export "root" (type $r)))"#
            .into(),
    );
    fs::write(
        root.0.join("in.wasm"),
        r#"(module
      (import "p" "root" (type $r (sub struct)))
      (type (func (result i32)))
      (type (cont 1))
      (func $start (type 1) i32.const 41)
      (elem declare func $start)
      (func (export "run") (type 1)
        struct.new_default 0 struct.get 0 0 ref.is_null
        ref.func $start cont.new 2 resume 2 i32.add))"#,
    )
    .unwrap();
    execute(&root, &opts, false);
}

#[test]
fn shared_heap_bounds_do_not_match_private_layouts() {
    let root = Temp::new("type-shared");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module
      (type $record (shared (struct (field i32))))
      (export "s" (type $record)))"#
            .into(),
    );
    let path = root.0.join("in.wasm");
    let client = r#"(module (import "p" "s" (type $s (sub (shared struct))))
      (func (export "run") (result i32)
          i32.const 42 struct.new $s struct.get $s 0))"#;
    for bound in ["any", "struct", "(shared array)"] {
        fs::write(&path, client.replace("(shared struct)", bound)).unwrap();
        let e = igata::generate(&path, &root.0.join("bad"), &opts).unwrap_err();
        assert!(e.contains("import bound"), "{e}");
    }
    fs::write(&path, client).unwrap();
    execute(&root, &opts, false);
    let mut bytes = b"\0asm\x01\0\0\0".to_vec();
    for (id, part) in [
        (2, &[1, 1, b'p', 1, b's', 5, 0, 0x65, 0x6b][..]),
        (1, &[1, 0x60, 0, 1, 0x7f]),
        (3, &[1, 1]),
        (7, &[1, 3, b'r', b'u', b'n', 0, 0]),
        (10, &[1, 11, 0, 0x41, 42, 0xfb, 0, 0, 0xfb, 2, 0, 0, 0xb]),
    ] {
        bytes.extend([id, part.len() as u8]);
        bytes.extend(part);
    }
    opts.binary_draft = "type-imports".into();
    fs::write(&path, bytes).unwrap();
    execute(&root, &opts, true);
}

#[test]
fn descriptor_imports_keep_names_and_recursive_edges() {
    let root = Temp::new("type-descriptor");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module
      (rec (type $row (descriptor $meta) (struct (field i32)))
           (type $meta (describes $row) (struct (field i32))))
      (export "row" (type $row)) (export "meta" (type $meta)))"#
            .into(),
    );
    fs::write(
        root.0.join("in.wasm"),
        r#"(module
      (import "p" "row" (type $data (sub struct)))
      (import "p" "meta" (type $info (sub eq)))
      (func (export "run") (result i32)
         i32.const 7 i32.const 42 struct.new $info struct.new_desc $data
         ref.get_desc $data struct.get $info 0))"#,
    )
    .unwrap();
    execute(&root, &opts, false);
}

#[test]
fn hidden_supertypes_precede_the_imported_subtype() {
    let root = Temp::new("type-super");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module
       (type $base (sub (struct)))
       (type $mid (sub $base (struct (field i32))))
       (type $child (sub final $mid (struct (field i32) (field i32))))
       (export "c" (type $child)))"#
            .into(),
    );
    let path = root.0.join("in.wasm");
    fs::write(
        &path,
        r#"(module (import "p" "c" (type $child (sub struct)))
      (type (func (result i32)))
      (func (export "run") (type 1)
          i32.const 7 i32.const 42 struct.new 0 struct.get 0 1))"#,
    )
    .unwrap();
    execute(&root, &opts, false);
    let mut bytes = b"\0asm\x01\0\0\0".to_vec();
    for (id, part) in [
        (2, &[1, 1, b'p', 1, b'c', 5, 0, 0x6b][..]),
        (1, &[1, 0x60, 0, 1, 0x7f]),
        (3, &[1, 1]),
        (7, &[1, 3, b'r', b'u', b'n', 0, 0]),
        (
            10,
            &[1, 13, 0, 0x41, 7, 0x41, 42, 0xfb, 0, 0, 0xfb, 2, 0, 1, 0xb],
        ),
    ] {
        bytes.extend([id, part.len() as u8]);
        bytes.extend(part);
    }
    opts.binary_draft = "type-imports".into();
    fs::write(&path, bytes).unwrap();
    execute(&root, &opts, true);
}

#[test]
fn public_supertypes_can_follow_their_subtype_in_the_client() {
    let root = Temp::new("type-public-super");
    let mut opts = igata::Options::default();
    let path = root.0.join("in.wasm");
    fs::write(
        &path,
        r#"(module (import "p" "c" (type $child (sub struct)))
      (import "p" "b" (type $base (sub struct)))
      (func (export "run") (result i32)
          i32.const 42 i32.const 7 struct.new 0 struct.get 1 0))"#,
    )
    .unwrap();
    for (base, valid) in [("$child", false), ("", true)] {
        opts.type_providers.insert(
            "p".into(),
            format!(
                r#"(module
           (type $base (sub {base} (struct (field i32))))
           (type $child (sub final $base (struct (field i32) (field i32))))
           (export "c" (type $child)) (export "b" (type $base)))"#
            ),
        );
        if valid {
            execute(&root, &opts, false);
        } else {
            let e = igata::generate(&path, &root.0.join("bad"), &opts).unwrap_err();
            assert!(e.contains("cyclic provider supertype"), "{e}");
        }
    }
}

#[test]
fn abstract_exports_preserve_heap_references_across_binary_and_text_inputs() {
    let root = Temp::new("abstract-heaps");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module
      (export "x" (type extern))
      (export "v" (type i31)))"#
            .into(),
    );
    let path = root.0.join("in.wasm");
    let client = r#"(module
        (import "p" "x" (type $handle (sub extern)))
        (import "p" "v" (type $value (sub eq)))
        (type (func (result i32)))
        (func (export "run") (type 2) (local (ref null $handle))
            ref.null 0 local.set 0 local.get 0 ref.is_null
            i32.const 41 ref.i31 ref.test (ref $value)
            i32.const 40 i32.add i32.add))"#;
    for invalid in [
        client.replace("sub extern", "sub any"),
        client.replace("sub eq", "sub struct"),
        client.replace("ref.null 0", "struct.new_default 0"),
        client.replace("ref.null 0", "struct.new_default $handle"),
    ] {
        fs::write(&path, invalid).unwrap();
        assert!(igata::generate(&path, &root.0.join("bad"), &opts).is_err());
    }
    fs::write(&path, client).unwrap();
    execute(&root, &opts, false);
    let mut provider = b"\0asm\x01\0\0\0".to_vec();
    provider.extend([7, 9, 2, 1, b'x', 5, 0x6f, 1, b'v', 5, 0x6c]);
    opts.type_providers
        .insert("p".into(), igata::type_provider(&provider).unwrap());
    let mut bytes = b"\0asm\x01\0\0\0".to_vec();
    let code = &[
        1, 1, 0x63, 0, 0xd0, 0, 0x21, 0, 0x20, 0, 0xd1, 0x41, 41, 0xfb, 28, 0xfb, 20, 1, 0x41, 40,
        0x6a, 0x6a, 0xb,
    ];
    for (id, part) in [
        (
            2,
            &[
                2, 1, b'p', 1, b'x', 5, 0, 0x6f, 1, b'p', 1, b'v', 5, 0, 0x6d,
            ][..],
        ),
        (1, &[1, 0x60, 0, 1, 0x7f]),
        (3, &[1, 2]),
        (7, &[1, 3, b'r', b'u', b'n', 0, 0]),
    ] {
        bytes.extend([id, part.len() as u8]);
        bytes.extend(part);
    }
    bytes.extend([10, 2 + code.len() as u8, 1, code.len() as u8]);
    bytes.extend(code);
    opts.binary_draft = "type-imports".into();
    fs::write(&path, bytes).unwrap();
    execute(&root, &opts, true);
}

#[test]
fn concrete_layout_and_abstract_export_share_the_type_index_space() {
    let root = Temp::new("abstract-mixed");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module
      (type $parent (sub (struct)))
      (type $child (sub final $parent (struct (field i32))))
      (export "child" (type $child))
      (export "x" (type (shared noextern)))
      (export "n" (type none)))"#
            .into(),
    );
    fs::write(
        root.0.join("in.wasm"),
        r#"(module
        (import "p" "x" (type $handle (sub (shared extern))))
        (import "p" "child" (type $record (sub struct)))
        (import "p" "n" (type $n (sub array)))
        (type (func (result i32)))
        (func (export "run") (type 3)
            ref.null $handle ref.is_null
            ref.null 2 ref.is_null i32.add
            i32.const 40 struct.new 1 struct.get 1 0 i32.add))"#,
    )
    .unwrap();
    execute(&root, &opts, false);
}

#[test]
fn nominal_private_values_hide_their_representation() {
    let root = Temp::new("private-identity");
    let opts = igata::Options::default();
    let path = root.0.join("in.wasm");
    let client = r#"(module
      (type $a (export "Secret") (private i32))
      (type $b (private i32))
      (type $copy (struct (field i32)))
      (type (func (result i32)))
      (func (export "run") (type 3) (local $v anyref)
          (local.set $v (private.new $a (i32.const 42)))
          local.get $v ref.test (ref $b) if unreachable end
          local.get $v ref.test (ref 2) if unreachable end
          local.get $v ref.test (ref struct) if unreachable end
          local.get $v ref.test (ref eq) if unreachable end
          local.get $v ref.cast (ref 0) private.get 0 0))"#;
    for bad in [
        client.replace("private.new", "struct.new"),
        client.replace("private.get", "struct.get"),
        client.replace("private.get 0 0", "private.get 1 0"),
        client.replace("private.get 0 0", "private.get 0 1"),
        client.replace("private i32", "private i8"),
        client.replace("$v anyref", "$v eqref"),
    ] {
        fs::write(&path, &bad).unwrap();
        assert!(
            igata::generate(&path, &root.0.join("bad"), &opts).is_err(),
            "accepted {bad}"
        );
    }
    fs::write(&path, client).unwrap();
    execute(&root, &opts, false);
}

#[test]
fn private_type_imports_are_opaque() {
    let root = Temp::new("private-opaque");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module
      (type $id (export "id") (private i32)))"#
            .into(),
    );
    let path = root.0.join("in.wasm");
    let client = r#"(module
        (import "p" "id" (type $id))
        (type $local (private i32))
        (func (export "run") (result i32)
          i32.const 42 private.new $local
          i32.const 1 private.new $local ref.test (ref $id) if unreachable end
          private.get $local 0))"#;
    for bad in [
        client.replace("(type $id)", "(type $id (sub eq))"),
        client.replace("private.new $local", "private.new $id"),
        client.replace("private.new $local", "struct.new $id"),
        client.replace("private.get $local", "private.get $id"),
    ] {
        fs::write(&path, bad).unwrap();
        assert!(igata::generate(&path, &root.0.join("bad"), &opts).is_err());
    }
    fs::write(&path, client).unwrap();
    execute(&root, &opts, false);
}

#[test]
fn duplicate_private_imports_share_the_original_identity() {
    let root = Temp::new("private-alias");
    let mut opts = igata::Options::default();
    let provider = r#"(module (type $secret (export "a") (export "b") (private i64)))"#;
    opts.type_providers.insert("p".into(), provider.into());
    opts.type_providers.insert("q".into(), provider.into());
    let client = r#"(module
        (import "p" "a" (type $left))
        (import "p" "b" (type $right))
        (import "q" "a" (type $other))
        (type (func (result i32)))
        (func $pass (param (ref null $left)) (result (ref null $right)) local.get 0)
        (func (export "run") (type 3)
          ref.null 1 call $pass ref.is_null i32.const 41 i32.add))"#;
    let path = root.0.join("in.wasm");
    fs::write(
        &path,
        client.replace("(result (ref null $right))", "(result (ref null $other))"),
    )
    .unwrap();
    assert!(igata::generate(&path, &root.0.join("bad"), &opts).is_err());
    fs::write(&path, client).unwrap();
    execute(&root, &opts, false);
}

#[test]
fn recursive_private_fields_preserve_value_types_and_nominal_casts() {
    let root = Temp::new("private-recursive");
    let opts = igata::Options::default();
    fs::write(
        root.0.join("in.wasm"),
        r#"(module
      (rec (type $node (private i32 (ref null $node) i64 f64))
           (type $peer (private i32 (ref null $node) i64 f64)))
      (global $root (mut (ref null $node)) ref.null $node)
      (func $new (param i32)
        (global.set $root (private.new $node (local.get 0) (global.get $root)
          (i64.const 10) (f64.const 3.0))))
      (func (export "run") (result i32)
        i32.const 32 call $new i32.const 7 call $new
        global.get $root ref.test (ref $peer) if unreachable end
        global.get $root private.get $node 1 private.get $node 0
        global.get $root private.get $node 2 i32.wrap_i64 i32.add))"#,
    )
    .unwrap();
    execute(&root, &opts, false);
}

#[test]
fn private_initializers_and_subtypes_do_not_expose_the_payload() {
    let root = Temp::new("private-initializer");
    let opts = igata::Options::default();
    let path = root.0.join("in.wasm");
    for bad in [
        "(global eqref i32.const 42 private.new $id)",
        "(global structref ref.null $id)",
        "(type $a (array eqref)) (global (ref $a) i32.const 42 private.new $id i32.const 1 array.new $a)",
        "(type $s (struct (field eqref))) (global (ref $s) i32.const 42 private.new $id struct.new $s)",
        "(type $a (sub (struct (field eqref)))) (type $b (sub $a (struct (field (ref $id)))))",
        "(type $a (sub (func (result structref)))) (type $b (sub $a (func (result (ref $id)))))",
    ] {
        fs::write(&path, format!("(module (type $id (private i32)) {bad})")).unwrap();
        let err = igata::generate(&path, &root.0.join("bad"), &opts).unwrap_err();
        assert!(err.contains("private values"), "{bad}: {err}");
    }
    fs::write(
        &path,
        r#"(module
       (type $id (private i32))
       (global $start anyref i32.const 42 private.new $id)
       (func (export "run") (result i32)
         global.get $start ref.cast (ref $id) private.get $id 0))"#,
    )
    .unwrap();
    execute(&root, &opts, false);
}

#[test]
fn binary_clients_can_reference_but_not_construct_a_private_wat_export() {
    let root = Temp::new("binary-private");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module (type $key (export "k") (private i64)))"#.into(),
    );
    opts.binary_draft = "type-imports".into();
    let path = root.0.join("in.wasm");
    for (op, positive) in [(&[0xfb, 1, 0][..], false), (&[0xd0, 0][..], true)] {
        let mut bytes = b"\0asm\x01\0\0\0".to_vec();
        for (id, part) in [
            (2, &[1, 1, b'p', 1, b'k', 5, 0, 0x6e][..]),
            (1, &[1, 0x60, 0, 1, 0x7f]),
            (3, &[1, 1]),
            (7, &[1, 3, b'r', b'u', b'n', 0, 0]),
        ] {
            bytes.extend([id, part.len() as u8]);
            bytes.extend(part);
        }
        let n = 6 + op.len() as u8;
        bytes.extend([10, n + 2, 1, n, 0]);
        bytes.extend(op);
        bytes.extend([0xd1, 0x41, 41, 0x6a, 11]);
        fs::write(&path, bytes).unwrap();
        if positive {
            execute(&root, &opts, true);
        } else {
            let err = igata::generate(&path, &root.0.join("bad"), &opts).unwrap_err();
            assert!(err.contains("private type has no public fields"), "{err}");
        }
    }
}

#[test]
fn forwarded_private_and_abstract_imports_keep_their_origin() {
    let root = Temp::new("forwarded-types");
    let path = root.0.join("in.wasm");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "origin".into(),
        r#"(module
        (type $secret (export "Key") (private i32))
        (export "Handle" (type extern)))"#
            .into(),
    );
    opts.type_providers.insert(
        "proxy".into(),
        r#"(module
        (import "origin" "Key" (type $key))
        (import "origin" "Handle" (type $h (sub extern)))
        (export "Key" (type $key))
        (export "Alias" (type $h)))"#
            .into(),
    );
    let api = r#"(module
        (import "proxy" "Key" (type $key))
        (import "proxy" "Alias" (type $external (sub extern)))
        (type $record (struct (field (ref null $key)) (field (ref null $external)) (field i32)))
        (export "Row" (type $record))
        (export "Handle" (type $external))
        (export "Token" (type $key)))"#;
    fs::write(
        &path,
        r#"(module
      (import "api" "Row" (type $r (sub struct)))
      (import "api" "Handle" (type $h (sub extern)))
      (import "api" "Token" (type $t))
      (import "origin" "Key" (type $original))
      (func $pass (param (ref null $original)) (result (ref null $t)) local.get 0)
      (func (export "run") (result i32)
          ref.null 3 call $pass ref.null $h i32.const 42
          struct.new $r struct.get $r 2))"#,
    )
    .unwrap();
    for invalid in [
        api.replace("(type $key)", "(type $key (sub eq))"),
        api.replace("\"proxy\" \"Alias\"", "\"api\" \"Handle\""),
        api.replace("\"proxy\" \"Alias\"", "\"proxy\" \"absent\""),
    ] {
        opts.type_providers.insert("api".into(), invalid);
        assert!(igata::generate(&path, &root.0.join("bad"), &opts).is_err());
    }
    opts.type_providers.insert("api".into(), api.into());
    execute(&root, &opts, false);
}

#[test]
fn cross_provider_recursion_is_distinct_from_a_reexport_cycle() {
    let root = Temp::new("provider-cycle");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "a".into(),
        r#"(module
        (import "b" "Edges" (type $e (sub array)))
        (type $n (export "Node") (struct (field (ref null $e)) (field i32))))"#
            .into(),
    );
    opts.type_providers.insert(
        "b".into(),
        r#"(module
        (import "a" "Node" (type $n (sub struct)))
        (type $e (export "Edges") (array (ref null $n))))"#
            .into(),
    );
    fs::write(
        root.0.join("in.wasm"),
        r#"(module
      (import "a" "Node" (type $n (sub struct)))
      (type (func (result i32)))
      (func (export "run") (type 1)
        struct.new_default 0 struct.get 0 0 ref.is_null i32.const 41 i32.add))"#,
    )
    .unwrap();
    execute(&root, &opts, false);
}

#[test]
fn binary_provider_reexports_and_uses_an_imported_type() {
    let root = Temp::new("binary-forwarded");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module (type $n (export "n") (struct (field i32))))"#.into(),
    );
    let mut proxy = b"\0asm\x01\0\0\0".to_vec();
    for (id, raw) in [
        (2, &[1, 1, b'p', 1, b'n', 5, 0, 0x6b][..]),
        (1, &[1, 0x5f, 1, 0x63, 0, 0]),
        (7, &[2, 1, b'r', 5, 1, 1, b'k', 5, 0]),
    ] {
        proxy.extend([id, raw.len() as u8]);
        proxy.extend(raw);
    }
    opts.type_providers
        .insert("q".into(), igata::type_provider(&proxy).unwrap());
    let mut bytes = b"\0asm\x01\0\0\0".to_vec();
    let code = &[
        0, 0x41, 42, 0xfb, 0, 1, 0xfb, 0, 0, 0xfb, 2, 0, 0, 0xfb, 2, 1, 0, 11,
    ];
    for (id, part) in [
        (
            2,
            &[
                2, 1, b'q', 1, b'r', 5, 0, 0x6b, 1, b'q', 1, b'k', 5, 0, 0x6b,
            ][..],
        ),
        (1, &[1, 0x60, 0, 1, 0x7f]),
        (3, &[1, 2]),
        (7, &[1, 3, b'r', b'u', b'n', 0, 0]),
    ] {
        bytes.extend([id, part.len() as u8]);
        bytes.extend(part);
    }
    bytes.extend([10, 2 + code.len() as u8, 1, code.len() as u8]);
    bytes.extend(code);
    opts.binary_draft = "type-imports".into();
    fs::write(root.0.join("in.wasm"), bytes).unwrap();
    execute(&root, &opts, true);
}

#[test]
fn opaque_layouts_are_validated_before_erasure() {
    let root = Temp::new("opaque-payload");
    let mut opts = igata::Options::default();
    let path = root.0.join("in.wat");
    for (i, field) in ["bogus", "i8", "(mut i32)", "(ref null $missing)", "(ref)"]
        .iter()
        .enumerate()
    {
        opts.type_providers.insert(
            "p".into(),
            format!(r#"(module (type $id (export "id") (private {field})))"#),
        );
        opts.type_providers.insert(
            "proxy".into(),
            r#"(module (import "p" "id" (type $id)) (export "id" (type $id)))"#.into(),
        );
        for name in ["p", "proxy"] {
            fs::write(
                &path,
                format!(r#"(module (import "{name}" "id" (type $id)))"#),
            )
            .unwrap();
            assert!(
                igata::generate(&path, &root.0.join(format!("bad-{name}-{i}")), &opts).is_err(),
                "accepted {field} from {name}"
            );
        }
    }
    opts.type_providers.insert(
        "p".into(),
        r#"(module
           (type $id (export "id") (private (ref null $hidden) vec.i8 stringref))
           (type $hidden (struct (field i32))))"#
            .into(),
    );
    igata::generate(&path, &root.0.join("valid"), &opts).unwrap();
}
