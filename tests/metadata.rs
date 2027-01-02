use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("igata-metadata-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn inspect(&self, module: &[u8]) -> String {
        let input = self.0.join("input.wasm");
        fs::write(&input, module).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_igata"))
            .arg("inspect")
            .arg(input)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }
    fn source(&self, module: &[u8], hot: &[usize]) -> String {
        let input = self.0.join("input.wasm");
        fs::write(&input, module).unwrap();
        let out = self.0.join("guest");
        igata::generate(
            &input,
            &out,
            &igata::Options {
                jobs: 1,
                hot_funcs: hot.to_vec(),
                ..Default::default()
            },
        )
        .unwrap();
        fs::read_to_string(out.join("src/part0.rs")).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn u32_leb(bytes: &mut Vec<u8>, mut value: usize) {
    while value >= 128 {
        bytes.push((value as u8) | 128);
        value >>= 7;
    }
    bytes.push(value as u8);
}
fn section(bytes: &mut Vec<u8>, name: &str, payload: &[u8]) {
    let mut contents = vec![];
    u32_leb(&mut contents, name.len());
    contents.extend(name.bytes());
    contents.extend(payload);
    bytes.push(0);
    u32_leb(bytes, contents.len());
    bytes.extend(contents);
}
fn module() -> Vec<u8> {
    wat::parse_str(
        r#"(module
      (type $t (func (result i32)))
      (table 2 funcref)
      (elem (i32.const 0) func 0 1)
      (func (export "a") (result i32) block nop end i32.const 7)
      (func (export "b") (result i32) block nop end i32.const 8)
      (func (export "indirect") (param i32) (result i32) local.get 0 call_indirect (type $t))
      (func (export "direct") (result i32) call 1))"#,
    )
    .unwrap()
}
fn cold(source: &str, id: usize) -> bool {
    assert!(source.contains(&format!("pub fn f{id}(")));
    source.contains(&format!("#[cold]pub fn f{id}("))
}

#[test]
fn optimization_priority_overrides_startup_order_but_profiles_win() {
    let dir = Fixture::new("priority");
    let mut wasm = module();
    // Function 0 runs once. Function 1 has a two-byte startup priority,
    // an optimization priority and an unknown future record suffix.
    section(
        &mut wasm,
        "metadata.code.compilation_priority",
        &[2, 0, 1, 0, 2, 0, 127, 1, 1, 0, 4, 0x81, 1, 3, 0xff],
    );
    let out = dir.source(&wasm, &[]);
    assert!(cold(&out, 0) && !cold(&out, 1));
    let profile = dir.source(&wasm, &[0]);
    assert!(!cold(&profile, 0) && cold(&profile, 1));
    let log = dir.inspect(&wasm);
    assert!(log.contains("compilation: 129") && log.contains("optimization: Some(3)"));
}

#[test]
fn frequencies_and_offsets_are_relative_to_the_start_of_locals() {
    let dir = Fixture::new("frequency");
    for (offset, frequency, hot) in [
        (1, 127, true),
        (1, 33, true),
        (1, 0, false),
        (2, 40, false),
        (1, 99, false),
    ] {
        let mut wasm = module();
        section(
            &mut wasm,
            "metadata.code.instr_freq",
            &[1, 3, 1, offset, 1, frequency],
        );
        let out = dir.source(&wasm, &[]);
        assert_eq!(cold(&out, 0), hot);
        assert!(!cold(&out, 1));
    }
}

#[test]
fn indirect_weights_do_not_change_dispatch_or_bounds_checks() {
    let dir = Fixture::new("targets");
    let mut wasm = module();
    section(
        &mut wasm,
        "metadata.code.call_targets",
        &[1, 2, 1, 3, 4, 0, 90, 1, 10],
    );
    let out = dir.source(&wasm, &[]);
    assert!(!cold(&out, 0) && cold(&out, 1));
    let guest = dir.0.join("guest");
    fs::write(
        guest.join("src/main.rs"),
        r#"
        use igata_guest::{Instance,Limits,Trap};
        fn main(){
            let mut vm=Instance::new((),Limits::default()).unwrap();
            assert_eq!(vm.export_indirect(0),Ok(7));
            assert_eq!(vm.export_indirect(1),Ok(8));
            assert_eq!(vm.export_indirect(2),Err(Trap::TableOutOfBounds));
        }
    "#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
            .arg(guest.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn malformed_optional_metadata_is_ignored() {
    let dir = Fixture::new("malformed");
    let base = module();
    let expected = dir.source(&base, &[]);
    for bytes in [
        &[1, 2, 1, 3, 4, 0, 70, 1, 31][..],
        &[1, 2, 1, 3, 4, 0, 60, 0, 20],
        &[1, 2, 1, 3, 3, 0, 70, 1],
        &[1, 2, 1, 3, 2, 99, 100],
        &[1, 2, 1, 1, 2, 0, 100],
        &[1, 2, 1, 3, 2, 0, 99, 1],
        &[255, 255, 255, 255, 15],
    ] {
        let mut wasm = base.clone();
        section(&mut wasm, "metadata.code.call_targets", bytes);
        assert_eq!(dir.source(&wasm, &[]), expected);
    }
    let mut wasm = base;
    for _ in 0..2 {
        section(
            &mut wasm,
            "metadata.code.compilation_priority",
            &[1, 0, 1, 0, 1, 0],
        );
    }
    assert_eq!(dir.source(&wasm, &[]), expected);
}

#[test]
fn inspect_extended_names_without_copying_paths_to_output() {
    let dir = Fixture::new("names");
    let mut wasm = wat::parse_str(
        r#"(module (type (func (param i32))) (tag (type 0)) (table 1 funcref) (memory 1)
      (global i32 (i32.const 0)) (elem (i32.const 0) func 0) (data (i32.const 0) "x")
      (func (export "run") (type 0) block loop nop end end))"#,
    )
    .unwrap();
    let mut names = vec![];
    for (id, s) in [
        (1, "private/build/source"),
        (3, "inside"),
        (5, "table0"),
        (6, "heap"),
        (7, "counter"),
        (8, "slots"),
        (9, "bytes"),
        (11, "error"),
        (12, "argument"),
        (13, "payload"),
    ] {
        let mut map = vec![1, 0];
        if matches!(id, 3 | 12 | 13) {
            map.extend([1, u8::from(id == 3)]);
        }
        map.push(s.len() as u8);
        map.extend(s.bytes());
        names.extend([id, map.len() as u8]);
        names.extend(map);
    }
    section(&mut wasm, "name", &names);
    let log = dir.inspect(&wasm);
    for line in [
        "label 0.1 \"inside\"",
        "table 0 \"table0\"",
        "memory 0 \"heap\"",
        "global 0 \"counter\"",
        "element 0 \"slots\"",
        "data 0 \"bytes\"",
        "tag 0 \"error\"",
        "parameter 0.0 \"argument\"",
        "tag-parameter 0.0 \"payload\"",
    ] {
        assert!(log.contains(line), "{line} in {log}");
    }
    assert!(!log.contains("private/build"));
    dir.source(&wasm, &[]);
    for f in fs::read_dir(dir.0.join("guest/src")).unwrap().flatten() {
        if f.path().is_file() {
            let data = fs::read(f.path()).unwrap();
            assert!(!String::from_utf8_lossy(&data).contains("private/build"));
        }
    }
}

#[test]
fn hot_metadata_on_alias_promotes_its_emitted_body() {
    let dir = Fixture::new("alias");
    let mut wasm = wat::parse_str(
        r#"(module
        (func (export "canonical") (result i32) block nop end i32.const 1)
        (func (export "same") (result i32) block nop end i32.const 1)
        (func (export "other") (result i32) block nop end i32.const 2))"#,
    )
    .unwrap();
    section(
        &mut wasm,
        "metadata.code.compilation_priority",
        &[1, 1, 1, 0, 2, 0, 1],
    );
    let hinted = dir.source(&wasm, &[]);
    assert!(!hinted.contains("pub fn f1("));
    assert!(!cold(&hinted, 0) && cold(&hinted, 2));
    assert_eq!(hinted, dir.source(&wasm, &[1]));
}

#[test]
fn inspect_preserves_utf8_names_and_quotes() {
    let dir = Fixture::new("quoted-names");
    let mut wasm = wat::parse_str("(module (func) (func) (func))").unwrap();
    // Standard name-section strings are length-prefixed in UTF-8 bytes,
    // not Unicode scalar values.
    let push_name = |out: &mut Vec<u8>, name: &str| {
        u32_leb(out, name.len());
        out.extend(name.as_bytes());
    };
    let mut module_name = vec![];
    push_name(&mut module_name, "計算 engine");
    let mut function_names = vec![];
    let expected_names = ["café number", "quoted \"name\"", "column\tname"];
    u32_leb(&mut function_names, expected_names.len());
    for (index, name) in expected_names.iter().enumerate() {
        u32_leb(&mut function_names, index);
        push_name(&mut function_names, name);
    }
    let mut names = vec![];
    for (id, payload) in [(0, module_name), (1, function_names)] {
        names.push(id);
        u32_leb(&mut names, payload.len());
        names.extend(payload);
    }
    section(&mut wasm, "name", &names);
    let log = dir.inspect(&wasm);
    let lines: Vec<_> = log
        .lines()
        .filter(|line| line.starts_with("name "))
        .collect();
    assert_eq!(
        lines,
        [
            r#"name module "計算 engine""#,
            r#"name function 0 "café number""#,
            r#"name function 1 "quoted \"name\"""#,
            r#"name function 2 "column\tname""#,
        ]
    );
}
