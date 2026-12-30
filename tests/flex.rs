//! The flexible-vector draft operation matrix on a 128-bit target.
use std::{fmt::Write, fs, process::Command};

fn operations(ty: &str) -> Vec<&'static str> {
    let mut ops = vec![
        "length",
        "splat",
        "extract_lane_imm_s",
        "extract_lane_imm_u",
        "replace_lane_imm",
        "extract_lane_s",
        "extract_lane_u",
        "replace_lane",
        "extract_lane_mod_s",
        "extract_lane_mod_u",
        "replace_lane_mod",
        "lshl",
        "lshr",
        "concat_lower_lower",
        "concat_lower_upper",
        "concat_upper_lower",
        "concat_upper_upper",
        "concat_even",
        "concat_odd",
        "oddeven",
        "load",
        "store",
        "neg",
        "abs",
        "add",
        "sub",
        "mul",
        "eq",
        "ne",
    ];
    if ty != "i8" {
        ops.push("reverse");
    }
    if !matches!(ty, "i8" | "i16") {
        ops.push("dup_odd");
    }
    if ty.starts_with('f') {
        ops.extend([
            "div",
            "sqrt",
            "pmin",
            "pmax",
            "lt",
            "gt",
            "le",
            "ge",
            "convert_s",
        ]);
        return ops;
    }
    ops.extend([
        "min_s",
        "max_s",
        "min_u",
        "max_u",
        "avgr_u",
        "add_sat_s",
        "add_sat_u",
        "sub_sat_s",
        "sub_sat_u",
        "shl",
        "shr_u",
        "shr_s",
        "lt_s",
        "lt_u",
        "le_s",
        "le_u",
        "gt_s",
        "gt_u",
        "ge_s",
        "ge_u",
    ]);
    if ty == "i8" {
        ops.extend(["and", "or", "xor", "not", "andnot", "bitselect"]);
    }
    if ty != "i8" {
        ops.extend(["narrow_s", "narrow_u"]);
    }
    if ty != "i64" {
        ops.extend([
            "any_true",
            "all_true",
            "widen_low_u",
            "widen_low_s",
            "widen_high_u",
            "widen_high_s",
        ]);
    }
    ops
}

fn function(ty: &str, op: &str, w: usize) -> String {
    let vec = format!("vec.{ty}");
    let scalar = if w < 32 { "i32" } else { ty };
    let mut result = vec.clone();
    let params: Vec<&str> = match op {
        "length" => {
            result = "i32".into();
            vec![]
        }
        "any_true" | "all_true" => {
            result = "i32".into();
            vec![vec.as_str()]
        }
        "splat" => vec![scalar],
        "extract_lane_imm_s" | "extract_lane_imm_u" => {
            result = scalar.into();
            vec![&vec]
        }
        "replace_lane_imm" => vec![&vec, scalar],
        "replace_lane" | "replace_lane_mod" => vec![&vec, "i32", scalar],
        "load" => vec!["i32"],
        "store" => vec!["i32", &vec],
        "neg" | "abs" | "sqrt" | "not" | "reverse" | "dup_odd" => vec![&vec],
        "convert_s" => vec![if w == 32 { "vec.i32" } else { "vec.i64" }],
        "bitselect" => vec![&vec, &vec, &vec],
        "lshl" | "lshr" | "shr_s" | "shr_u" | "shl" => vec![&vec, "i32"],
        _ if op.starts_with("extract") => {
            result = scalar.into();
            vec![&vec, "i32"]
        }
        _ if op.starts_with("narrow") => {
            result = format!("vec.i{}", w / 2);
            vec![&vec, &vec]
        }
        _ if op.starts_with("widen") => {
            result = format!("vec.i{}", w * 2);
            vec![&vec]
        }
        _ => vec![&vec, &vec],
    };
    let mut body = String::new();
    for i in 0..params.len() {
        write!(body, "local.get {i} ").unwrap();
    }
    write!(body, "{vec}.{op}").unwrap();
    if op.contains("_imm") {
        write!(body, " {}", 128 / w - 1).unwrap();
    }
    if op == "store" {
        body.push_str(" local.get 0 v128.load");
    }
    format!(
        "(func (export \"{ty}.{op}\") (param {}) (result {result}) {body})\n",
        params.join(" ")
    )
}

fn binary_opcode(lane: usize, op: &str) -> u8 {
    let key = if lane >= 4 && matches!(op, "neg" | "abs" | "add" | "sub" | "mul") {
        format!("float.{op}")
    } else {
        op.to_owned()
    };
    match key.as_str() {
        "length" => 0x0,
        "splat" => 0x10,
        "extract_lane_imm_u" => 0x11,
        "extract_lane_imm_s" => 0x12,
        "replace_lane_imm" => 0x13,
        "extract_lane_u" => 0x14,
        "extract_lane_s" => 0x15,
        "replace_lane" => 0x16,
        "extract_lane_mod_u" => 0x17,
        "extract_lane_mod_s" => 0x18,
        "replace_lane_mod" => 0x19,
        "lshl" => 0x20,
        "lshr" => 0x21,
        "concat_lower_lower" => 0x22,
        "concat_lower_upper" => 0x23,
        "concat_upper_lower" => 0x24,
        "concat_upper_upper" => 0x25,
        "concat_even" => 0x26,
        "concat_odd" => 0x27,
        "oddeven" => 0x28,
        "reverse" => 0x29,
        "dup_odd" => 0x2a,
        "add" => 0x30,
        "sub" => 0x31,
        "mul" => 0x32,
        "neg" => 0x33,
        "min_u" => 0x34,
        "min_s" => 0x35,
        "max_u" => 0x36,
        "max_s" => 0x37,
        "avgr_u" => 0x38,
        "abs" => 0x39,
        "add_sat_u" => 0x40,
        "add_sat_s" => 0x41,
        "sub_sat_u" => 0x42,
        "sub_sat_s" => 0x43,
        "shl" => 0x50,
        "shr_u" => 0x51,
        "shr_s" => 0x52,
        "and" => 0x53,
        "or" => 0x54,
        "xor" => 0x55,
        "not" => 0x56,
        "andnot" => 0x57,
        "bitselect" => 0x58,
        "any_true" => 0x60,
        "all_true" => 0x61,
        "eq" => 0x70,
        "ne" => 0x71,
        "lt_u" => 0x72,
        "lt_s" => 0x73,
        "lt" => 0x74,
        "le_u" => 0x75,
        "le_s" => 0x76,
        "le" => 0x77,
        "gt_s" => 0x78,
        "gt_u" => 0x79,
        "gt" => 0x7a,
        "ge_u" => 0x7b,
        "ge_s" => 0x7c,
        "ge" => 0x7d,
        "load" => 0x80,
        "store" => 0x87,
        "float.neg" => 0x90,
        "float.abs" => 0x91,
        "pmin" => 0x92,
        "pmax" => 0x93,
        "float.add" => 0x94,
        "float.sub" => 0x95,
        "div" => 0x96,
        "float.mul" => 0x97,
        "sqrt" => 0x98,
        "convert_s" => 0xa0,
        "narrow_s" => 0xa1,
        "narrow_u" => 0xa2,
        "widen_low_u" => 0xa3,
        "widen_low_s" => 0xa4,
        "widen_high_u" => 0xa5,
        "widen_high_s" => 0xa6,
        _ => panic!("missing {op}"),
    }
}

// Assemble an independent matrix. Only the placeholder NOPs in code
// bodies are replaced. Names, indices and memory immediates stay intact.
fn binary_matrix() -> Vec<u8> {
    let mut source = String::from("(module (memory 1)\n");
    let mut patches = vec![];
    let types = ["i8", "i16", "i32", "i64", "f32", "f64"];
    for (lane, ty) in types.iter().enumerate() {
        let w = ty[1..].parse().unwrap();
        for op in operations(ty) {
            let mut func = function(ty, op, w);
            let code = binary_opcode(lane, op);
            let mut seq = vec![0x7a - lane as u8, code];
            if code >= 128 {
                seq.push(1)
            }
            let mut keyword = format!("vec.{ty}.{op}");
            if op.contains("_imm") {
                write!(&mut keyword, " {}", 128 / w - 1).unwrap();
                seq.push((128 / w - 1) as u8);
            }
            func = func.replace(&keyword, &"nop ".repeat(seq.len()));
            for name in types {
                func = func.replace(&format!("vec.{name}"), "v128");
            }
            source.push_str(&func);
            patches.push(seq);
        }
    }
    source.push(')');
    let mut bytes = wat::parse_str(source).unwrap();
    let mut offsets = vec![];
    for p in wasmparser::Parser::new(0).parse_all(&bytes) {
        if let wasmparser::Payload::CodeSectionEntry(body) = p.unwrap() {
            let mut reader = body.get_operators_reader().unwrap();
            while !reader.eof() {
                let (op, at) = reader.read_with_offset().unwrap();
                if matches!(op, wasmparser::Operator::Nop) {
                    offsets.push(at as usize);
                    break;
                }
            }
        }
    }
    assert_eq!(offsets.len(), 311);
    for (at, patch) in offsets.into_iter().zip(patches) {
        let dst = &mut bytes[at..at + patch.len()];
        assert!(dst.iter().all(|&b| b == 1));
        dst.copy_from_slice(&patch);
    }
    bytes
}

#[test]
fn full_binary_flexible_vector_table() {
    matrix(true)
}

#[test]
fn full_flexible_vector_table() {
    matrix(false)
}

fn matrix(binary: bool) {
    let dir =
        std::env::temp_dir().join(format!("igata-flex-table-{binary}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("table.wat");
    let out = dir.join("out");
    let mut wat = String::from("(module (memory 1)\n");
    let mut names = String::new();
    for ty in ["i8", "i16", "i32", "i64", "f32", "f64"] {
        let w = ty[1..].parse().unwrap();
        for op in operations(ty) {
            wat.push_str(&function(ty, op, w).replace("v128.load", &format!("vec.{ty}.load")));
            writeln!(names, "{ty}.{op}").unwrap();
        }
    }
    assert_eq!(names.lines().count(), 311);
    wat.push(')');
    if binary {
        fs::write(&input, binary_matrix()).unwrap()
    } else {
        fs::write(&input, wat).unwrap()
    }
    igata::generate(
        &input,
        &out,
        &igata::Options {
            binary_draft: if binary {
                "flexible-vectors".into()
            } else {
                String::new()
            },
            split_crates: 4,
            split: 12,
            jobs: 4,
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(out.join("src/names"), names).unwrap();
    fs::copy("tests/fixtures/flex_table.in", out.join("src/main.rs")).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
            .arg(out.join("Cargo.toml"))
            .args(if cfg!(feature = "native-simd") {
                vec!["--features", "native-simd"]
            } else {
                vec![]
            })
            .env("CARGO_PROFILE_DEV_PANIC", "abort")
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unknown_operations_and_invalid_lane_immediates_are_rejected() {
    let dir = std::env::temp_dir().join(format!("igata-flex-invalid-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("bad.wat");
    for body in [
        "vec.i8.popcnt",
        "vec.i8.reverse",
        "vec.i16.dup_odd",
        "vec.f32.narrow_s",
        "vec.f32.widen_low_u",
        "vec.i64.all_true",
        "vec.i32.and",
        "vec.f64.convert_u",
        "vec.i8.extract_lane_imm_s 16",
        "vec.f32.replace_lane_imm 4",
        "vec.i64.extract_lane_imm 2",
    ] {
        // A polymorphic stack isolates operator validation from arity.
        fs::write(&input, format!("(module (func unreachable {body} drop))")).unwrap();
        assert!(igata::compile(&input, &dir.join("out")).is_err(), "{body}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cross_lane_type_matrix() {
    let dir = std::env::temp_dir().join(format!("igata-flex-types-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("in.wasm");
    let types = ["i8", "i16", "i32", "i64", "f32", "f64"];
    for (i, a) in types.iter().enumerate() {
        for (j, b) in types.iter().enumerate() {
            for binary in [false, true] {
                if binary {
                    let mut bytes = b"\0asm\x01\0\0\0".to_vec();
                    bytes.extend([
                        1,
                        6,
                        1,
                        0x60,
                        1,
                        0x7a - i as u8,
                        1,
                        0x7a - j as u8,
                        3,
                        2,
                        1,
                        0,
                        10,
                        6,
                        1,
                        4,
                        0,
                        0x20,
                        0,
                        0x0b,
                    ]);
                    fs::write(&path, bytes).unwrap();
                } else {
                    fs::write(
                        &path,
                        format!("(module (func (param vec.{a}) (result vec.{b}) local.get 0))"),
                    )
                    .unwrap();
                }
                let result = igata::generate(
                    &path,
                    &dir.join("out"),
                    &igata::Options {
                        binary_draft: if binary {
                            "flexible-vectors".into()
                        } else {
                            String::new()
                        },
                        ..Default::default()
                    },
                );
                assert_eq!(
                    result.is_ok(),
                    i == j,
                    "{a} to {b}, binary={binary}: {:?}",
                    result.err()
                );
            }
        }
    }
    for body in [
        "i32.const 7 vec.i8.splat vec.i16.abs drop",
        "i32.const 7 vec.i16.splat vec.f32.extract_lane_imm_u 1 drop",
        "i32.const 0 vec.i32.load vec.f32.sqrt drop",
    ] {
        fs::write(&path, format!("(module (memory 1) (func {body}))")).unwrap();
        assert!(igata::compile(&path, &dir.join("out")).is_err(), "{body}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn genuine_shared_refs_are_not_lane_markers() {
    let dir = std::env::temp_dir().join(format!("igata-shared-vector-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("mixed.wasm");
    let mut bytes = b"\0asm\x01\0\0\0".to_vec();
    bytes.extend([
        1, 9, 1, 0x60, 2, 0x63, 0x65, 0x6f, 0x7a, 1, 0x7f, 3, 2, 1, 0, 10, 13, 1, 11, 0, 0x20, 0,
        0xd1, 0x20, 1, 0x7a, 0x11, 0, 0x6a, 0xb,
    ]);
    fs::write(&path, bytes).unwrap();
    igata::generate(
        &path,
        &dir.join("out"),
        &igata::Options {
            binary_draft: "flexible-vectors".into(),
            ..Default::default()
        },
    )
    .unwrap();
    fs::remove_dir_all(dir).unwrap();
}
