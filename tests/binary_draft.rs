use std::{fs, process::Command};

fn module(parts: &[(u8, &[u8])]) -> Vec<u8> {
    let mut b = b"\0asm\x01\0\0\0".to_vec();
    for &(id, data) in parts {
        assert!(data.len() < 128);
        b.extend([id, data.len() as u8]);
        b.extend(data);
    }
    b
}

const FUNC: &[u8] = &[1, 0x60, 0, 1, 0x7f];
const EXPORT: &[u8] = &[1, 3, b'r', b'u', b'n', 0, 0];
fn code(ops: &[u8]) -> Vec<u8> {
    let mut b = vec![1, (ops.len() + 2) as u8, 0];
    b.extend(ops);
    b.push(0xb);
    b
}

fn run(mode: &str, b: &[u8], expected: i32) {
    let dir = std::env::temp_dir().join(format!("igata-binary-{mode}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("guest.wasm");
    fs::write(&path, b).unwrap();
    let out = dir.join("project");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_igata"));
    cmd.arg("compile")
        .arg(&path)
        .arg("--binary-draft")
        .arg(mode)
        .arg("-o")
        .arg(&out);
    if mode == "type-imports" {
        let p = dir.join("types.wat");
        fs::write(
            &p,
            r#"(module (type $t (struct (field i32))) (export "r" (type $t)))"#,
        )
        .unwrap();
        cmd.arg("--type-provider").arg(format!("p={}", p.display()));
    }
    let result = cmd.output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    fs::write(
        out.join("src/main.rs"),
        format!(
            r#"use igata_guest::{{Instance,Limits}};
fn main(){{let mut vm=Instance::new((),Limits::default()).unwrap();
assert_eq!(vm.export_run(),Ok({expected}));}}"#
        ),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1"])
            .current_dir(&out)
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn vector_bytes_are_only_opcodes_in_draft_mode() {
    // Use a vector local and a second function with a vector parameter.
    let types = [2, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7a, 1, 0x7f];
    let bodies = [
        2, 13, 1, 1, 0x7a, 0x41, 37, 0x7a, 0x10, 0x22, 0, 0x10, 1, 0x01, 0xb, 7, 0, 0x20, 0, 0x7a,
        0x11, 15, 0x0b,
    ];
    let b = module(&[(1, &types), (3, &[2, 0, 1]), (7, EXPORT), (10, &bodies)]);
    run("flexible-vectors", &b, 37);
}

#[test]
fn string_section_globals_and_literals() {
    let b = module(&[
        (1, FUNC),
        (3, &[1, 0]),
        (14, &[0, 2, 4, 0xf0, 0x9f, 0xa6, 0x80, 1, b'A']),
        (6, &[1, 0x64, 0, 0xfb, 0x82, 1, 0, 0x0b]),
        (7, EXPORT),
        (
            10,
            &code(&[0x23, 0, 0xfb, 0x82, 1, 1, 0xfb, 0x88, 1, 0xfb, 0x85, 1]),
        ),
    ]);
    run("stringref", &b, 3);
}

#[test]
fn finite_code_environment() {
    let b = module(&[
        (1, &[2, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7f, 1, 0x7f]),
        (3, &[1, 0]),
        (5, &[1, 0, 1]),
        (14, &[0, 0]),
        (7, EXPORT),
        (
            10,
            &code(&[0x41, 35, 0x41, 0, 0x41, 7, 0xfb, 39, 0, 0, 1, 0, 0x14, 1]),
        ),
        (
            11,
            &[1, 0, 0x41, 0, 0x0b, 7, 0, 0x20, 0, 0x41, 7, 0x6a, 0x0b],
        ),
    ]);
    run("jit-interface", &b, 42);
}

#[test]
fn import_precedes_local_type_indices() {
    let b = module(&[
        (2, &[1, 1, b'p', 1, b'r', 5, 0, 0x6b]),
        (1, FUNC),
        (3, &[1, 1]),
        (7, EXPORT),
        (10, &code(&[0x41, 23, 0xfb, 0, 0, 0xfb, 2, 0, 0])),
    ]);
    run("type-imports", &b, 23);
}
