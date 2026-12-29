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

#[test]
fn full_flexible_vector_table() {
    let dir = std::env::temp_dir().join(format!("igata-flex-table-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("table.wat");
    let out = dir.join("out");
    let mut wat = String::from("(module (memory 1)\n");
    let mut names = String::new();
    for ty in ["i8", "i16", "i32", "i64", "f32", "f64"] {
        let w = ty[1..].parse().unwrap();
        for op in operations(ty) {
            wat.push_str(&function(ty, op, w));
            writeln!(names, "{ty}.{op}").unwrap();
        }
    }
    assert_eq!(names.lines().count(), 311);
    wat.push(')');
    fs::write(&input, wat).unwrap();
    igata::generate(
        &input,
        &out,
        &igata::Options {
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
