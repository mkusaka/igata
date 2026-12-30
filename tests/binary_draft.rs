use std::{fs, process::Command};

fn size(out: &mut Vec<u8>, mut n: usize) {
    while n >= 128 {
        out.push(128 | n as u8);
        n >>= 7;
    }
    out.push(n as u8);
}

fn module(parts: &[(u8, &[u8])]) -> Vec<u8> {
    let mut b = b"\0asm\x01\0\0\0".to_vec();
    for &(id, data) in parts {
        b.push(id);
        size(&mut b, data.len());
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
    run_with(mode, b, expected, "()");
}

fn run_with(mode: &str, b: &[u8], expected: i32, host: &str) {
    let dir = std::env::temp_dir().join(format!(
        "igata-binary-{mode}-{expected}-{}",
        std::process::id()
    ));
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
        let p = dir.join("types.wasm");
        fs::write(
            &p,
            module(&[
                (
                    1,
                    &[
                        2, 0x5f, 1, 0x7f, 0, 0x4e, 2, 0x5f, 1, 0x63, 2, 0, 0x5e, 0x63, 1, 0,
                    ],
                ),
                (7, &[3, 1, b'r', 5, 0, 1, b's', 5, 1, 1, b'a', 5, 2]),
            ]),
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
fn main(){{let mut vm=Instance::new({host},Limits::default()).unwrap();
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
fn compact_groups_preserve_draft_table_types_and_names() {
    let imports = [
        2, 1, b'p', 0, 0x7f, 2, 1, b'a', 1, 0x64, 0, 1, 1, b'm', 2, 0, 1, 1, b'q', 0, 0x7e, 1,
        0x63, 0, 2, 2, 1, b'b', 1, b'c',
    ];
    let ops = [0xfc, 16, 0, 0xfc, 16, 1, 0x6a, 0xfc, 16, 2, 0x6a];
    let b = module(&[
        (1, FUNC),
        (2, &imports),
        (3, &[1, 0]),
        (7, EXPORT),
        (10, &code(&ops)),
    ]);
    run("stringref", &b, 5);
}

#[test]
fn compact_groups_bind_vector_globals_in_order() {
    let imports = [
        2, 1, b'p', 0, 0x7f, 2, 1, b'a', 3, 0x7a, 0, 1, b'b', 3, 0x78, 0, 1, b'q', 0, 0x7e, 3,
        0x7a, 0, 2, 1, b'c', 1, b'd',
    ];
    let ops = [0x23, 0, 0x7a, 0x11, 15, 0x23, 3, 0x7a, 0x11, 15, 0x6a];
    let b = module(&[
        (1, FUNC),
        (2, &imports),
        (3, &[1, 0]),
        (7, EXPORT),
        (10, &code(&ops)),
    ]);
    run_with(
        "flexible-vectors",
        &b,
        42,
        r#"{
        use igata_guest::{Host, Trap};
        struct Globals;
        impl Host for Globals {
            fn call(&mut self, _: &str, _: &str, _: &[u64], _: &mut [u8]) -> Result<Vec<u64>,Trap> {
                Err(Trap::UnknownImport)
            }
            fn global128(&mut self, module: &str, name: &str) -> Result<u128, Trap> {
                let value = match (module, name) {
                    ("p", "a") => 11,
                    ("p", "b") => 13,
                    ("q", "c") => 19,
                    ("q", "d") => 31,
                    _ => return Err(Trap::UnknownImport),
                };
                Ok((value as u128) << 120)
            }
        }
        Globals
    }"#,
    );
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
fn unused_environment_checks_bindings_without_requiring_code_memory() {
    let b = module(&[
        (1, FUNC),
        (3, &[1, 0]),
        (14, &[0, 2, 0, 0, 5, 0]),
        (7, EXPORT),
        (10, &code(&[0x41, 43])),
    ]);
    run("jit-interface", &b, 43);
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

#[test]
fn reject_truncated_sections_and_ambiguous_or_unassigned_operands() {
    let dir = std::env::temp_dir().join(format!("igata-malformed-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("input.wasm");
    let out = dir.join("out");
    let reject = |mode: &str, b: Vec<u8>| {
        fs::write(&path, b).unwrap();
        let opts = igata::Options {
            binary_draft: mode.to_string(),
            ..Default::default()
        };
        assert!(igata::generate(&path, &out, &opts).is_err());
        assert!(!out.join("Cargo.toml").exists());
    };
    let guest = |ops: &[u8]| module(&[(1, FUNC), (3, &[1, 0]), (7, EXPORT), (10, &code(ops))]);
    for op in [
        &[0x7a, 0x11, 16][..],
        &[0x78, 0x84, 1],
        &[0x76, 0x32],
        &[0x79, 0x80, 0x80, 0x80, 0x80, 0x80],
    ] {
        reject("flexible-vectors", guest(op));
    }
    for bad in [
        &[0, 1, 1, 0xff][..],
        &[0, 1, 18],
        &[1, 0],
        &[0, 0, 0],
        &[0, 1, 6, 0xed, 0xa0, 0x80, 0xed, 0xb0, 0x80],
    ] {
        reject("stringref", module(&[(14, bad)]));
    }
    reject("stringref", module(&[(14, &[0, 0]), (14, &[0, 0])]));
    reject("stringref", guest(&[0xfb, 0x82, 1, 0]));
    reject("stringref", guest(&[0x10, 0xff, 0xff, 0xff, 0xff, 0x0f]));
    reject("jit-interface", guest(&[0xfb, 39, 1, 0, 0, 0]));
    reject("jit-interface", guest(&[0xfb, 39, 0, 0, 0, 0]));
    for imports in [
        &[1, 1, b'p', 0, 0x7f, 1, 1, b'a', 3, 0x7f, 0][..],
        &[1, 1, b'p', 0, 0x7e, 5, 0, 0x6a, 2, 1, b'a'],
        &[1, 1, b'p', 0, 0x7e, 5, 1, 0x6a, 0],
    ] {
        reject("type-imports", module(&[(2, imports)]));
    }
    reject("type-imports", guest(&[0x41, 1]));
    reject("unknown", guest(&[0x41, 1]));
    for imports in [
        &[1, 1, b'p', 0, 0x7f, 1, 1, b'a', 3, 0x64][..],
        &[1, 1, b'p', 0, 0x7e, 3, 0x64, 0, 2, 1, b'a'],
        &[1, 1, b'p', 1, b'x', 0x7f, 0],
        &[1, 1, b'p', 0, 0x7e, 0x7f, 0, 0],
    ] {
        reject("stringref", module(&[(2, imports)]));
    }
    reject("stringref", b"(module)".to_vec());
    assert!(igata::type_provider(&module(&[(7, &[1, 1, b'x', 5, 0])])).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn data_and_ordinary_immediates_are_never_rewritten() {
    // 0x7a is also the signed one-byte encoding of -6. The data bytes
    // contain an invalid vector instruction and the word "call".
    let b = module(&[
        (1, FUNC),
        (3, &[1, 0]),
        (5, &[1, 0, 1]),
        (7, EXPORT),
        (10, &code(&[0x41, 0x7a])),
        (
            11,
            &[
                1, 0, 0x41, 0, 0x0b, 7, 0x7a, 0xff, 0xff, b'c', b'a', b'l', b'l',
            ],
        ),
    ]);
    run("flexible-vectors", &b, -6);
}

// Execute every string opcode with independently assembled binary inputs.
// Each result is checked inside the guest before continuing to the next case.
#[test]
fn all_string_opcodes_including_gc_and_view_encodings() {
    let mut body = vec![2, 1, 0x61, 1, 0x6a]; // iterator and arrayref locals
    let mut seen = std::collections::BTreeSet::new();
    let mut emit = |b: &mut Vec<u8>, op: u8| {
        seen.insert(op);
        b.extend([0xfb, op, 1]);
        if matches!(op,0x80..=0x82|0x86|0x87|0x8b..=0x8e|0x92|0x94|0x95|0x9b) {
            b.push(0)
        }
    };
    let check = |b: &mut Vec<u8>, value: u8| b.extend([0x41, value, 0x47, 0x04, 0x40, 0, 0xb]);
    let number = |b: &mut Vec<u8>, value: u8| b.extend([0x41, value]);
    for op in [0x83, 0x84, 0x85, 0x8a] {
        emit(&mut body, 0x82);
        emit(&mut body, op);
        check(&mut body, 1);
    }
    emit(&mut body, 0x82);
    emit(&mut body, 0x82);
    emit(&mut body, 0x88);
    emit(&mut body, 0x85);
    check(&mut body, 2);
    for (write, read) in [(0x86, 0x80), (0x87, 0x81), (0x8d, 0x8b), (0x8e, 0x8c)] {
        emit(&mut body, 0x82);
        number(&mut body, 8);
        emit(&mut body, write);
        check(&mut body, 1);
        number(&mut body, 8);
        number(&mut body, 1);
        emit(&mut body, read);
        emit(&mut body, 0x82);
        emit(&mut body, 0x89);
        check(&mut body, 1);
    }
    for op in [0x91, 0x92, 0x93, 0x94, 0x95, 0x99, 0x9a, 0x9b, 0x9c] {
        emit(&mut body, 0x82);
        emit(&mut body, if op < 0x98 { 0x90 } else { 0x98 });
        if matches!(op, 0x92 | 0x94 | 0x95 | 0x9b) {
            number(&mut body, 8)
        }
        if op != 0x99 {
            number(&mut body, 0)
        }
        if !matches!(op, 0x99 | 0x9a) {
            number(&mut body, 1)
        }
        emit(&mut body, op);
        if matches!(op, 0x93 | 0x9c) {
            emit(&mut body, 0x82);
            emit(&mut body, 0x89);
        }
        if matches!(op, 0x92 | 0x94 | 0x95) {
            check(&mut body, 1);
        }
        check(&mut body, if op == 0x9a { 37 } else { 1 });
    }
    emit(&mut body, 0x82);
    emit(&mut body, 0xa0);
    body.extend([0x21, 0]);
    for op in [0xa2, 0xa3, 0xa4, 0xa1] {
        body.extend([0x20, 0]);
        if op != 0xa1 {
            number(&mut body, 1)
        }
        emit(&mut body, op);
        if op == 0xa4 {
            emit(&mut body, 0x82);
            emit(&mut body, 0x89)
        }
        check(&mut body, if op == 0xa1 { 37 } else { 1 });
    }
    for (write, read) in [(0xb2, 0xb0), (0xb3, 0xb1), (0xb6, 0xb4), (0xb7, 0xb5)] {
        number(&mut body, 1);
        body.extend([0xfb, 7, if read == 0xb1 { 2 } else { 1 }, 0x21, 1]);
        emit(&mut body, 0x82);
        body.extend([0x20, 1]);
        number(&mut body, 0);
        emit(&mut body, write);
        check(&mut body, 1);
        body.extend([0x20, 1]);
        number(&mut body, 0);
        number(&mut body, 1);
        emit(&mut body, read);
        emit(&mut body, 0x82);
        emit(&mut body, 0x89);
        check(&mut body, 1);
    }
    assert_eq!(seen.len(), 39);
    number(&mut body, 39);
    body.push(0x0b);
    let mut section = vec![1];
    size(&mut section, body.len());
    section.extend(body);
    let types = [3, 0x60, 0, 1, 0x7f, 0x5e, 0x78, 1, 0x5e, 0x77, 1];
    let b = module(&[
        (1, &types),
        (3, &[1, 0]),
        (5, &[1, 0, 1]),
        (14, &[0, 1, 1, 37]),
        (7, EXPORT),
        (10, &section),
    ]);
    run("stringref", &b, 39);
}

#[test]
fn active_and_passive_string_segments_keep_their_declared_table() {
    let b = module(&[
        (1, FUNC),
        (3, &[1, 0]),
        (4, &[2, 0x70, 0, 0, 0x64, 0, 2]),
        (7, EXPORT),
        (
            9,
            &[
                2, 6, 1, 0x41, 0, 0xb, 0x64, 1, 0xd0, 0x64, 0xb, 5, 0x64, 1, 0xd0, 0x64, 0xb,
            ],
        ),
        (
            10,
            &code(&[
                0x41, 1, 0x41, 0, 0x41, 1, 0xfc, 12, 1, 1, 0x41, 0, 0x25, 1, 0xd1, 0x41, 1, 0x25,
                1, 0xd1, 0x6a,
            ]),
        ),
    ]);
    run("stringref", &b, 2);
}

#[test]
fn compact_type_imports_keep_group_order_and_recursive_layouts() {
    let imports = [
        2, 1, b'p', 0, 0x7f, 2, 1, b's', 5, 0, 0x6b, 1, b'a', 5, 0, 0x6a, 1, b'p', 0, 0x7e, 5, 0,
        0x6b, 2, 1, b'r', 1, b'r',
    ];
    let b = module(&[
        (2, &imports),
        (1, FUNC),
        (3, &[1, 4]),
        (7, EXPORT),
        (
            10,
            &code(&[
                0x41, 13, 0xfb, 7, 1, 0xfb, 0, 0, 0xfb, 2, 0, 0, 0xd4, 0xfb, 15, 0xfb, 0, 2, 0xfb,
                2, 3, 0,
            ]),
        ),
    ]);
    run("type-imports", &b, 13);
    // Forward all four imports using the original expanded type indices.
    let forwarding = module(&[(2, &imports), (7, &[2, 1, b'a', 5, 1, 1, b'r', 5, 3])]);
    let text = igata::type_provider(&forwarding).unwrap();
    assert!(text.contains("(type $provider_1)"));
    assert!(text.contains("(type $provider_3)"));
}

#[test]
fn recursive_provider_imports_remap_both_sides_and_keep_function_indices() {
    // Provider types 1 and 2 become consumer types 0 and 1. Their two
    // declarations occupy one recursion group before local function type 2.
    let b = module(&[
        (
            2,
            &[
                2, 1, b'p', 1, b's', 5, 0, 0x6b, 1, b'p', 1, b'a', 5, 0, 0x6a,
            ],
        ),
        (1, FUNC),
        (3, &[1, 2]),
        (7, EXPORT),
        (
            10,
            &code(&[
                0x41, 17, 0xfb, 7, 1, 0xfb, 0, 0, 0xfb, 2, 0, 0, 0xd4, 0xfb, 15,
            ]),
        ),
    ]);
    run("type-imports", &b, 17);
}

#[test]
fn code_environment_reads_the_bound_memory_not_the_code_bytes() {
    // The code is stored in memory 0. Its own memory index 0 resolves
    // to memory 1, which holds the raw bits of the f32 value 49.0.
    let b = module(&[
        (1, FUNC),
        (3, &[1, 0]),
        (5, &[2, 0, 1, 0, 1]),
        (14, &[0, 1, 2, 1]),
        (7, EXPORT),
        (
            10,
            &code(&[0x41, 0, 0x41, 8, 0xfb, 39, 0, 0, 0, 0, 0x14, 0]),
        ),
        (
            11,
            &[
                2, 0, 0x41, 0, 0x0b, 8, 0, 0x41, 0, 0x2a, 2, 0, 0xa8, 0x0b, 2, 1, 0x41, 0, 0xb, 4,
                0, 0, 0x44, 0x42,
            ],
        ),
    ]);
    run("jit-interface", &b, 49);
}

#[test]
fn environment_binary_table_tag_and_type_bindings() {
    let b = module(&[
        (
            1,
            &[3, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 0, 0],
        ),
        (3, &[2, 0, 1]),
        (4, &[1, 0x70, 0, 1]),
        (5, &[1, 0, 1]),
        (13, &[1, 0, 2]),
        (14, &[0, 3, 1, 0, 4, 0, 5, 1]),
        (7, EXPORT),
        (9, &[1, 0, 0x41, 0, 11, 1, 1]),
        (
            10,
            &[
                2, 16, 0, 0x41, 27, 0x41, 0, 0x41, 9, 0xfb, 39, 0, 0, 1, 0, 0x14, 1, 11, 7, 0,
                0x20, 0, 0x41, 2, 0x6c, 11,
            ],
        ),
        (
            11,
            &[1, 0, 0x41, 0, 11, 9, 0, 0x20, 0, 0x41, 0, 0x11, 0, 0, 11],
        ),
    ]);
    run("jit-interface", &b, 54);
}
