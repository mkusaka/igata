#![cfg(feature = "components")]
use std::{fs, path::PathBuf, process::Command};
struct Temp(PathBuf);
impl Temp {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "igata-component-draft-{label}-{}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn generate(&self, source: impl AsRef<[u8]>, options: &igata::Options) -> Result<(), String> {
        let path = self.0.join("input");
        fs::write(&path, source).unwrap();
        igata::generate(&path, &self.0.join("out"), options)
    }
    fn run(&self, driver: &str) {
        let root = self.0.join("out");
        let guest = fs::read_to_string(root.join("src/lib.rs")).unwrap();
        for marker in ["igata.core-source.v1", "igata.core-slot.v1"] {
            assert!(!guest.contains(marker));
        }
        fs::write(root.join("src/main.rs"), driver).unwrap();
        assert!(
            Command::new(env!("CARGO"))
                .args(["run", "--quiet", "--offline", "-j1"])
                .current_dir(root)
                .status()
                .unwrap()
                .success()
        );
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const MIXED: &str = r#"(component
   (core module $head
     (memory (export "first") 1)
     (global i32 i32.const 111)
     (func (export "noise") (result i32) i32.const 5))
   (core instance $head-i (instantiate $head))
   (core module $m
      (type $a freezable (struct (field (mut i32))))
      (type $b (freeze $a) (struct (field i32)))
      (type $bytes (array i8))
      (memory $m 1)
      (data (i32.const 64) "xyz")
      (global $g stringref (string.const "🦀"))
      (func (export "run") (result i32)
         pause
         i32.const 12 f32.const 4 f32.store_f16 $m
         i32.const 12 f32.load_f16 $m i32.trunc_f32_s
         f32.const 3 f16x8.splat f16x8.extract_lane 7 i32.trunc_f32_s i32.add
         i32.const 17 struct.new $a ref.freeze $b $a struct.get $b 0 i32.add
         i32.const 7 vec.i8.splat i32.const 4 vec.i8.extract_lane_u i32.add
         global.get $g string.measure_wtf16 i32.add
         i32.const 64 i32.const 3 array.new_memory $bytes $m i32.const 1 array.get_u $bytes i32.add
         i32.const 64 i32.const 3 string.new_utf8 $m string.measure_wtf16 i32.add)
      (func (export "ceil") (result i32)
         f32.const 1 f32.const 0x1p-100 f32.add_ceil i32.reinterpret_f32))
   (core instance $a (instantiate $m))
   (core instance $b (instantiate $m))
   (alias core export $a "run" (core func $run-a))
   (alias core export $b "run" (core func $run-b))
   (alias core export $b "ceil" (core func $ceil-b))
   (func (export "first") (result u32) (canon lift (core func $run-a)))
   (func (export "second") (result u32) (canon lift (core func $run-b)))
   (func (export "ceil") (result u32) (canon lift (core func $ceil-b))))"#;

#[test]
fn repeated_instances_relocate_draft_instructions_and_helpers() {
    let temp = Temp::new("mixed");
    temp.generate(
        MIXED,
        &igata::Options {
            split_crates: 3,
            ..Default::default()
        },
    )
    .unwrap();
    temp.run(r#"use igata_guest::{Instance,Limits,ComponentValue as V};
    fn main(){let mut vm=Instance::new((),Limits::default()).unwrap();
        for name in ["first","second","first"]{assert_eq!(vm.invoke_component(name,&[]),Ok(Some(V::Unsigned(157))));}
        assert_eq!(vm.invoke_component("ceil",&[]),Ok(Some(V::Unsigned(0x3f800001))));
        assert_eq!(&vm.rt.memory[12..14],&[0,0]);}"#);
}

#[test]
fn nested_core_roundtrip_preserves_extracted_drafts_and_rejects_invalid_sources() {
    let temp = Temp::new("extracted");
    let path = temp.0.join("src.wat");
    fs::write(&path, format!("(component {MIXED})")).unwrap();
    let bytes = igata::component::read_component(&path).unwrap();
    let options = igata::Options {
        extract_core: Some(1),
        ..Default::default()
    };
    temp.generate(&bytes, &options).unwrap();
    temp.run(
        r#"use igata_guest::{Instance,Limits};
      fn main(){let mut vm=Instance::new((),Limits::default()).unwrap();
      assert_eq!(vm.export_run(),Ok(157));assert_eq!(vm.export_ceil(),Ok(0x3f800001));}"#,
    );
    let mut corrupt = bytes;
    let at = corrupt.windows(3).rposition(|s| s == b"xyz").unwrap();
    corrupt[at] = b'v';
    assert!(temp.generate(&corrupt, &options).is_err());
    for bad in [
        MIXED.replace("f16x8.extract_lane 7", "f16x8.extract_lane 8"),
        MIXED.replace("string.new_utf8 $m", "string.new_utf8 $missing"),
        MIXED.replace("i32.const 17 struct.new", "i64.const 17 struct.new"),
    ] {
        assert!(temp.generate(bad, &Default::default()).is_err());
    }
}

fn component_bytes(sections: &[(u8, &[u8])]) -> Vec<u8> {
    use wasm_encoder::Encode;
    let mut core = b"\0asm\x01\0\0\0".to_vec();
    for &(id, raw) in sections {
        core.push(id);
        raw.encode(&mut core);
    }
    let shell = wat::parse_str(
        r#"(component
       (core module $m (func (export "run") (result i32) i32.const 0))
       (core instance $i (instantiate $m))
       (alias core export $i "run" (core func $run))
       (func (export "run") (result u32) (canon lift (core func $run))))"#,
    )
    .unwrap();
    let mut out = shell[..8].to_vec();
    let mut r = wasmparser::BinaryReader::new(&shell[8..], 8);
    while !r.eof() {
        let id = r.read_u8().unwrap();
        let len = r.read_var_u32().unwrap() as usize;
        let data = r.read_bytes(len).unwrap();
        out.push(id);
        (if id == 1 { &core[..] } else { data }).encode(&mut out);
    }
    out
}
fn result(n: u32) -> String {
    format!(
        r#"use igata_guest::{{ComponentValue as V,Instance,Limits}};
       fn main(){{let mut vm=Instance::new((),Limits::default()).unwrap();
       assert_eq!(vm.invoke_component("run",&[]),Ok(Some(V::Unsigned({n}))));}}"#
    )
}
const FUNC: &[u8] = &[1, 0x60, 0, 1, 0x7f];
const EXPORT: &[u8] = &[1, 3, b'r', b'u', b'n', 0, 0];
fn code(ops: &[u8]) -> Vec<u8> {
    let mut body = vec![1, (ops.len() + 2) as u8, 0];
    body.extend(ops);
    body.push(11);
    body
}

#[test]
fn binary_component_string_section_and_literal_globals() {
    let temp = Temp::new("binary-string");
    let bytes = component_bytes(&[
        (1, FUNC),
        (3, &[1, 0]),
        (14, &[0, 2, 4, 0xf0, 0x9f, 0xa6, 0x80, 1, b'A']),
        (6, &[1, 0x64, 0, 0xfb, 0x82, 1, 0, 11]),
        (7, EXPORT),
        (
            10,
            &code(&[0x23, 0, 0xfb, 0x82, 1, 1, 0xfb, 0x88, 1, 0xfb, 0x85, 1]),
        ),
    ]);
    assert!(temp.generate(&bytes, &Default::default()).is_err());
    temp.generate(
        &bytes,
        &igata::Options {
            binary_draft: "stringref".into(),
            ..Default::default()
        },
    )
    .unwrap();
    temp.run(&result(3));
}

#[test]
fn binary_component_dynamic_code() {
    let temp = Temp::new("binary-jit");
    let bytes = component_bytes(&[
        (1, &[2, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7f, 1, 0x7f]),
        (3, &[1, 0]),
        (5, &[1, 0, 1]),
        (14, &[0, 0]),
        (7, EXPORT),
        (
            10,
            &code(&[0x41, 35, 0x41, 0, 0x41, 7, 0xfb, 39, 0, 0, 1, 0, 0x14, 1]),
        ),
        (11, &[1, 0, 0x41, 0, 11, 7, 0, 0x20, 0, 0x41, 7, 0x6a, 11]),
    ]);
    temp.generate(
        bytes,
        &igata::Options {
            binary_draft: "jit-interface".into(),
            ..Default::default()
        },
    )
    .unwrap();
    temp.run(&result(42));
}

#[test]
fn binary_component_flexible_vectors() {
    let temp = Temp::new("binary-vec");
    let bytes = component_bytes(&[
        (1, FUNC),
        (3, &[1, 0]),
        (7, EXPORT),
        (10, &code(&[0x41, 37, 0x7a, 0x10, 0x7a, 0x11, 15])),
    ]);
    temp.generate(
        bytes,
        &igata::Options {
            binary_draft: "flexible-vectors".into(),
            ..Default::default()
        },
    )
    .unwrap();
    temp.run(&result(37));
}

#[test]
fn type_providers_compose_with_component_drafts() {
    let temp = Temp::new("provider");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module (type $r (export "r") (struct (field i32))))"#.into(),
    );
    let source = r#"(component
       (core module $m
          (import "p" "r" (type $r (sub struct)))
          (func (export "run") (result i32)
            string.const "two" string.measure_wtf16 struct.new $r struct.get $r 0))
       (core instance $i (instantiate $m))
       (alias core export $i "run" (core func $run))
       (func (export "run") (result u32) (canon lift (core func $run))))"#;
    temp.generate(source, &opts).unwrap();
    temp.run(&result(3));
    let bytes = component_bytes(&[
        (2, &[1, 1, b'p', 1, b'r', 5, 0, 0x6b]),
        (1, FUNC),
        (3, &[1, 1]),
        (7, EXPORT),
        (
            10,
            &code(&[
                0x43, 0, 0, 0xb8, 0x41, 0xfd, 0xa0, 2, 0xfd, 0xa1, 2, 5, 0xa8, 0xfb, 0, 0, 0xfb, 2,
                0, 0,
            ]),
        ),
    ]);
    opts.binary_draft = "type-imports".into();
    temp.generate(bytes, &opts).unwrap();
    temp.run(&result(23));
}

#[test]
fn compact_provider_aliases_work_through_nested_binary_imports() {
    let temp = Temp::new("compact-aliases");
    let mut opts = igata::Options {
        binary_draft: "type-imports".into(),
        ..Default::default()
    };
    opts.type_providers.insert(
        "p".into(),
        r#"(module (type $r (export "r") (struct (field i32))))"#.into(),
    );
    let forward = igata::type_provider(&{
        let mut m = b"\0asm\x01\0\0\0".to_vec();
        m.extend([2, 11, 1, 1, b'p', 0, 0x7f, 1, 1, b'r', 5, 0, 0x6b]);
        m.extend([7, 9, 2, 1, b'a', 5, 0, 1, b'b', 5, 0]);
        m
    })
    .unwrap();
    opts.type_providers.insert("q".into(), forward);
    // Skip a compact group with no items when finding the first descriptor.
    let imports = [
        2, 1, b'p', 0, 0x7f, 0, 1, b'q', 0, 0x7e, 5, 0, 0x6b, 2, 1, b'a', 1, b'b',
    ];
    let bytes = component_bytes(&[
        (2, &imports),
        (1, FUNC),
        (3, &[1, 2]),
        (7, EXPORT),
        (10, &code(&[0x41, 42, 0xfb, 0, 0, 0xfb, 2, 1, 0])),
    ]);
    temp.generate(bytes, &opts).unwrap();
    temp.run(&result(42));
}

#[test]
fn nested_clients_share_the_provider_declaration_across_aliases() {
    let temp = Temp::new("opaque-origin");
    let mut opts = igata::Options::default();
    let provider = r#"(module
        (type $key (export "Key") (export "Second") (private i64))
        (type $other (export "Other") (private i64)))"#;
    for name in ["p", "q"] {
        opts.type_providers.insert(name.into(), provider.into());
    }
    opts.type_providers.insert(
        "proxy".into(),
        r#"(module
        (import "p" "Second" (type $x))
        (export "Token" (type $x)))"#
            .into(),
    );
    let source = r#"(component
        (core module $producer
            (import "p" "Key" (type $k))
            (func (export "get") (result (ref null $k)) ref.null $k))
        (core instance $a (instantiate $producer))
        (core module $user
            (import "p" "Other" (type $unused))
            (import "proxy" "Token" (type $k))
            (import "a" "get" (func $get (result (ref null $k))))
            (func (export "run") (result i32)
              call $get ref.is_null i32.const 41 i32.add))
        (core instance $b (instantiate $user (with "a" (instance $a))))
        (core instance $c (instantiate $user (with "a" (instance $a))))
        (alias core export $c "run" (core func $run))
        (func (export "run") (result u32) (canon lift (core func $run))))"#;
    for replacement in [r#""q" "Key""#, r#""p" "Other""#] {
        let bad = source.replace(r#""proxy" "Token""#, replacement);
        assert!(temp.generate(bad, &opts).is_err(), "accepted {replacement}");
    }
    temp.generate(source, &opts).unwrap();
    temp.run(&result(42));
}

#[test]
fn binary_profiles_retain_assigned_operations_and_precompiled_helpers() {
    let temp = Temp::new("mixed-wire");
    let bytes = |flags: u8, lane: u8| {
        component_bytes(&[
            (1, FUNC),
            (3, &[1, 0]),
            (5, &[2, 0, 1, 0, 1]),
            (7, EXPORT),
            (
                10,
                &code(&[
                    0x41, 37, 0x7a, 0x10, 0x7a, 0x11, 15, // vector splat and extract
                    0x41, 0, 0x43, 0, 0, 0x80, 0x40, // address and f32.const 4
                    0xfc, 0x31, flags, 1, 17, // store into memory 1
                    0x41, 0, 0xfc, 0x30, 0x41, 1, 17, // load from memory 1
                    0xfd, 0xa0, 2, 0xfd, 0xa1, 2, lane, // half splat and extract
                    0x43, 0, 0, 0x80, 0x3f, 0xfc, 0x81, 1, // f32.add_ceil 1
                    0xa8, 0x6a,
                ]),
            ),
        ])
    };
    let opts = igata::Options {
        binary_draft: "flexible-vectors".into(),
        ..Default::default()
    };
    for (flags, lane) in [(0x42, 7), (0x61, 7), (0x41, 8)] {
        assert!(temp.generate(bytes(flags, lane), &opts).is_err());
    }
    temp.generate(bytes(0x40, 7), &opts).unwrap();
    temp.run(&result(42));

    let input = temp.0.join("precompiled.wat");
    fs::write(&input, MIXED).unwrap();
    let bytes = igata::component::read_component(&input).unwrap();
    temp.generate(bytes, &opts).unwrap();
    temp.run(&result(157).replace(r#""run""#, r#""second""#));
}

#[test]
fn binary16_array_targets_follow_provider_alias_relocation() {
    let temp = Temp::new("array-wire");
    let mut opts = igata::Options {
        binary_draft: "type-imports".into(),
        ..Default::default()
    };
    opts.type_providers.insert(
        "p".into(),
        r#"(module (type $r (export "r") (export "s") (array i8)))"#.into(),
    );
    // Imports 0 and 1 collapse to the same array. The local function
    // signature moves from 2 to 1. A stale target would reference that func.
    let bytes = component_bytes(&[
        (
            2,
            &[
                2, 1, b'p', 1, b'r', 5, 0, 0x6a, 1, b'p', 1, b's', 5, 0, 0x6a,
            ],
        ),
        (1, FUNC),
        (3, &[1, 2]),
        (7, EXPORT),
        (
            10,
            &code(&[
                0x41, 0xc0, 0, 0x41, 0xd1, 0, // 0x5140 encodes 42
                0xfb, 8, 1, 2, 0x41, 0, // array.new_fixed 1 2, byte index 0
                0xfc, 0x30, 0x20, 1, 0, 0xa8,
            ]),
        ),
    ]);
    temp.generate(bytes, &opts).unwrap();
    temp.run(&result(42));
}

#[test]
fn phased_initialization_and_runtime_guards_follow_component_start_order() {
    let temp = Temp::new("phases");
    let app =
        include_str!("guests/environment_phase.wat").replacen("(module", "(core module $m", 1);
    let source = format!(
        r#"(component
        (core module $pre (memory 1) (global i32 i32.const 0) (func $empty) (start $empty))
        (core instance $j (instantiate $pre))
        {app}
        (core instance $i (instantiate $m))
        (alias core export $i "check" (core func $check))
        (alias core export $i "read" (core func $read))
        (alias core export $i "saved" (core func $saved))
        (alias core export $i "run" (core func $run))
        (func (export "check") (result u32) (canon lift (core func $check)))
        (func (export "read") (result u32) (canon lift (core func $read)))
        (func (export "saved") (param "i" u32) (result u32) (canon lift (core func $saved)))
        (func (export "run") (param "ptr" u32) (param "length" u32) (result u32)
          (canon lift (core func $run))))"#
    );
    temp.generate(source, &Default::default()).unwrap();
    temp.run(r#"use igata_guest::{Instance,Limits,Trap,ComponentValue as V};
    fn main(){
        let mut vm=Instance::new((),Limits::default()).unwrap();
        assert_eq!(vm.invoke_component("check",&[]),Ok(Some(V::Unsigned(13))));
        assert_eq!(vm.invoke_component("read",&[]),Ok(Some(V::Unsigned(42))));
        for (at,n) in [(16,8),(48,4)] {
           assert_eq!(vm.invoke_component("run",&[V::Unsigned(at),V::Unsigned(n)]),Ok(Some(V::Unsigned(42))));
        }
        for i in [0,1]{
           let mut copy=vm.fork();
           assert_eq!(copy.invoke_component("saved",&[V::Unsigned(i)]),Err(Trap::Unreachable));
        }
    }"#);
}

#[test]
fn runtime_code_and_private_references_use_the_instantiating_module() {
    let temp = Temp::new("environment");
    let source = r#"(component
        (core module $m
            (type $word (func (param i32) (result i32)))
            (type $k (private i32))
            (memory $mem 1)
            (global $g (mut i32) i32.const 6)
            (table $actions 1 funcref)
            (tag $bad (param i32))
            (func $inc (type $word) local.get 0 i32.const 1 i32.add)
            (env $e (memory $mem) (func $inc) (type $word) (table $actions) (tag $bad) (global $g))
            (data (i32.const 0) "\00\20\00\23\00\6a\0b")
            (data $code_hint (i32.const 16) "\00\20\00\10\00\10\00\0b")
            (data (i32.const 32) "\00\20\00\08\00\0b")
            (func (export "make") (result anyref) i32.const 42 private.new $k)
            (func (export "test") (param anyref) (result i32) local.get 0 ref.test (ref $k))
            (func (export "run") (type $word)
              local.get 0 i32.const 0 i32.const 7 func.new $mem $word $e call_ref $word
              global.get $g i32.const 1 i32.add global.set $g)
            (func (export "hint") (type $word)
              local.get 0 i32.const 16 i32.const 8 func.new $mem $word $e call_ref $word)
            (func (export "raise") (type $word)
              (block $out (result i32)
                (try_table (catch $bad $out)
                   local.get 0 i32.const 32 i32.const 6 func.new $mem $word $e call_ref $word return)
                unreachable)))
        (core instance $a (instantiate $m))
        (core instance $b (instantiate $m))
        (core module $check
            (import "a" "make" (func $make (result anyref)))
            (import "a" "test" (func $same (param anyref) (result i32)))
            (import "b" "test" (func $other (param anyref) (result i32)))
            (func (export "same") (result i32)
              call $make call $same call $make call $other i32.sub))
        (core instance $c (instantiate $check (with "a" (instance $a)) (with "b" (instance $b))))
        (alias core export $a "run" (core func $first))
        (alias core export $b "run" (core func $second))
        (alias core export $b "hint" (core func $hint))
        (alias core export $b "raise" (core func $raise))
        (alias core export $c "same" (core func $same))
        (func (export "same") (result u32) (canon lift (core func $same)))
        (func (export "a") (param "n" u32) (result u32) (canon lift (core func $first)))
        (func (export "b") (param "n" u32) (result u32) (canon lift (core func $second)))
        (func (export "hint") (param "n" u32) (result u32) (canon lift (core func $hint)))
        (func (export "throw") (param "n" u32) (result u32) (canon lift (core func $raise))))"#;
    temp.generate(source, &Default::default()).unwrap();
    temp.run(r#"use igata_guest::{Instance,Limits,ComponentValue as V};
    fn main(){
        let mut vm=Instance::new((),Limits::default()).unwrap();
        assert_eq!(vm.invoke_component("same",&[]),Ok(Some(V::Unsigned(1))));
        for (name,result) in [("a",42),("b",42),("b",43),("a",43),("hint",38),("throw",36)]{
            assert_eq!(vm.invoke_component(name,&[V::Unsigned(36)]),Ok(Some(V::Unsigned(result))),"{name}");
        }
    }"#);
}

#[test]
fn draft_core_preserves_implicit_private_thread_types() {
    let dir = Temp::new("spawn-private");
    dir.generate(
        r#"(component
            (core type $entry (func (param i64)))
            (core func $spawn (canon thread.spawn-ref $entry))
            (core module $m
                (func (export "run") (result i32) pause i32.const 7))
            (core instance $i (instantiate $m))
            (alias core export $i "run" (core func $run))
            (func (export "run") (result u32) (canon lift (core func $run))))"#,
        &Default::default(),
    )
    .unwrap();
}
