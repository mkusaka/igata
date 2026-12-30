#![forbid(unsafe_code)]

use igata::{Trap, simd};
#[test]
fn standard_simd_matches_v8() {
    use std::{
        fmt::Write,
        io::Write as _,
        process::{Command, Stdio},
    };
    let a = 0x4000_0000_3f80_0000_3f00_0000_4080_0000;
    let b = 0xbf80_0000_4080_0000_3fa0_0000_c000_0000;
    let c = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210;
    let mut cases = Vec::new();
    let mut lines = String::new();
    for op in 0..=255 {
        let Some(arity) = simd::arity(op) else {
            continue;
        };
        let imm = if op == 13 {
            0x001f_011e_021d_031c_041b_051a_0619_0718
        } else {
            1
        };
        for (left, right) in [(a, b), (c, !c)] {
            let actual = simd::eval(op, left, right, c, imm).unwrap();
            cases.push((op, actual));
            writeln!(
                lines,
                "{op} {arity} {imm:032x} {left:032x} {right:032x} {c:032x}"
            )
            .unwrap();
        }
    }
    assert_eq!(cases.len(), 426);
    let mut child = Command::new("node")
        .arg("tests/fixtures/simd.cjs")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || pipe.write_all(lines.as_bytes()));
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap().unwrap();
    assert!(out.status.success());
    let answers = String::from_utf8(out.stdout).unwrap();
    assert_eq!(cases.len(), answers.lines().count());
    for ((op, actual), expected) in cases.into_iter().zip(answers.lines()) {
        assert_eq!(format!("{actual:032x}"), expected, "subopcode {op:#x}");
    }
}

#[test]
fn invalid_and_relaxed_operations() {
    use simd::eval;
    assert_eq!(simd::unary_integer::<0x95>(1), Err(Trap::Unreachable));
    assert_eq!(simd::unary_integer::<0x60>(0xff80), Ok(0x0180));
    assert_eq!(simd::binary_integer::<0x53>(1, 2), Err(Trap::Unreachable));
    assert_eq!(simd::binary_integer::<0x95>(0xffff, 2), Ok(0xfffe));
    for op in [0x00, 0x0c, 0x54, 0xa2, 0xe2, 0x114, u32::MAX] {
        assert_eq!(eval(op, 0, 0, 0, 0), Err(Trap::Unreachable));
    }
    assert_eq!(eval(0x15, 0, 0, 0, 16), Err(Trap::Unreachable));
    assert_eq!(eval(0x0d, 0, 0, 0, 32), Err(Trap::Unreachable));
    for op in 0x100..=0x113 {
        assert_eq!(eval(op, 0, 0, 0, 0).unwrap() & 0x7fff_ffff, 0);
    }
    let v = 1_f32.to_bits() as u128;
    assert_eq!(eval(0x105, v, v, v, 0), Ok(2_f32.to_bits() as u128));
    assert_eq!(eval(0x106, v, v, v, 0), Ok(0));
    assert_eq!(eval(0x109, 0xaa, 0x55, 0xf0, 0), Ok(0xa5));
    assert_eq!(eval(0x113, 0x01020304, 0x01010101, 4, 0), Ok(14));
}

#[test]
fn generated_guest_preserves_high_bits_and_traps() {
    use std::{fs, process::Command};
    let root = std::env::temp_dir().join(format!(
        "igata-vector-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let input = root.join("vectors.wat");
    let mut wat = include_str!("guests/vectors.wat")
        .trim_end()
        .strip_suffix(')')
        .unwrap()
        .to_owned();
    wat.push_str(&specialized_functions());
    wat.push(')');
    fs::write(&input, wat).unwrap();
    let runner = include_str!("fixtures/vectors.in")
        .trim_end()
        .strip_suffix('}')
        .unwrap();
    let driver = format!("{runner}{SPECIALIZED_CHECKS}}}");
    let profiles: &[&str] = if std::env::var_os("IGATA_SIMD_PROFILE_MATRIX").is_some() {
        &["dev", "fast-build", "balanced", "speed", "size"]
    } else {
        &["dev"]
    };
    for &profile in profiles {
        let dir = root.join(profile);
        let release = profile != "dev";
        igata::generate(
            &input,
            &dir,
            &igata::Options {
                split_crates: 3,
                profile: if release {
                    profile.into()
                } else {
                    String::new()
                },
                ..Default::default()
            },
        )
        .unwrap_or_else(|err| panic!("could not generate {profile} SIMD guest: {err}"));
        fs::write(dir.join("src/main.rs"), &driver).unwrap();

        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .args(["run", "--quiet", "-j1", "--offline", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_PROFILE_DEV_PANIC", "abort")
            .env("CARGO_PROFILE_RELEASE_PANIC", "abort");
        if cfg!(feature = "native-simd") {
            cargo.args(["--features", "native-simd"]);
        }
        if release {
            cargo.arg("--release");
        }
        let status = cargo.status().unwrap();
        assert!(
            status.success(),
            "{profile} SIMD guest exited with {status}"
        );
    }
    fs::remove_dir_all(root).unwrap();
}

fn specialized_functions() -> String {
    use std::fmt::Write;
    let mut wat = String::new();
    let ops = [
        (0x41, "f32x4.eq"),
        (0x42, "f32x4.ne"),
        (0x43, "f32x4.lt"),
        (0x44, "f32x4.gt"),
        (0x45, "f32x4.le"),
        (0x46, "f32x4.ge"),
        (0x47, "f64x2.eq"),
        (0x48, "f64x2.ne"),
        (0x49, "f64x2.lt"),
        (0x4a, "f64x2.gt"),
        (0x4b, "f64x2.le"),
        (0x4c, "f64x2.ge"),
        (0x5e, "f32x4.demote_f64x2_zero"),
        (0x5f, "f64x2.promote_low_f32x4"),
        (0x67, "f32x4.ceil"),
        (0x68, "f32x4.floor"),
        (0x69, "f32x4.trunc"),
        (0x6a, "f32x4.nearest"),
        (0x74, "f64x2.ceil"),
        (0x75, "f64x2.floor"),
        (0x7a, "f64x2.trunc"),
        (0x94, "f64x2.nearest"),
        (0xe0, "f32x4.abs"),
        (0xe1, "f32x4.neg"),
        (0xe3, "f32x4.sqrt"),
        (0xe4, "f32x4.add"),
        (0xe5, "f32x4.sub"),
        (0xe6, "f32x4.mul"),
        (0xe7, "f32x4.div"),
        (0xe8, "f32x4.min"),
        (0xe9, "f32x4.max"),
        (0xea, "f32x4.pmin"),
        (0xeb, "f32x4.pmax"),
        (0xec, "f64x2.abs"),
        (0xed, "f64x2.neg"),
        (0xef, "f64x2.sqrt"),
        (0xf0, "f64x2.add"),
        (0xf1, "f64x2.sub"),
        (0xf2, "f64x2.mul"),
        (0xf3, "f64x2.div"),
        (0xf4, "f64x2.min"),
        (0xf5, "f64x2.max"),
        (0xf6, "f64x2.pmin"),
        (0xf7, "f64x2.pmax"),
        (0xf8, "i32x4.trunc_sat_f32x4_s"),
        (0xf9, "i32x4.trunc_sat_f32x4_u"),
        (0xfa, "f32x4.convert_i32x4_s"),
        (0xfb, "f32x4.convert_i32x4_u"),
        (0xfc, "i32x4.trunc_sat_f64x2_s_zero"),
        (0xfd, "i32x4.trunc_sat_f64x2_u_zero"),
        (0xfe, "f64x2.convert_low_i32x4_s"),
        (0xff, "f64x2.convert_low_i32x4_u"),
        (0x101, "i32x4.relaxed_trunc_f32x4_s"),
        (0x102, "i32x4.relaxed_trunc_f32x4_u"),
        (0x103, "i32x4.relaxed_trunc_f64x2_s_zero"),
        (0x104, "i32x4.relaxed_trunc_f64x2_u_zero"),
        (0x109, "i8x16.relaxed_laneselect"),
        (0x10a, "i16x8.relaxed_laneselect"),
        (0x10b, "i32x4.relaxed_laneselect"),
        (0x10c, "i64x2.relaxed_laneselect"),
        (0x10d, "f32x4.relaxed_min"),
        (0x10e, "f32x4.relaxed_max"),
        (0x10f, "f64x2.relaxed_min"),
        (0x110, "f64x2.relaxed_max"),
        (0x23, "i8x16.eq"),
        (0x24, "i8x16.ne"),
        (0x25, "i8x16.lt_s"),
        (0x26, "i8x16.lt_u"),
        (0x27, "i8x16.gt_s"),
        (0x28, "i8x16.gt_u"),
        (0x29, "i8x16.le_s"),
        (0x2a, "i8x16.le_u"),
        (0x2b, "i8x16.ge_s"),
        (0x2c, "i8x16.ge_u"),
        (0x2d, "i16x8.eq"),
        (0x2e, "i16x8.ne"),
        (0x2f, "i16x8.lt_s"),
        (0x30, "i16x8.lt_u"),
        (0x31, "i16x8.gt_s"),
        (0x32, "i16x8.gt_u"),
        (0x33, "i16x8.le_s"),
        (0x34, "i16x8.le_u"),
        (0x35, "i16x8.ge_s"),
        (0x36, "i16x8.ge_u"),
        (0x37, "i32x4.eq"),
        (0x38, "i32x4.ne"),
        (0x39, "i32x4.lt_s"),
        (0x3a, "i32x4.lt_u"),
        (0x3b, "i32x4.gt_s"),
        (0x3c, "i32x4.gt_u"),
        (0x3d, "i32x4.le_s"),
        (0x3e, "i32x4.le_u"),
        (0x3f, "i32x4.ge_s"),
        (0x40, "i32x4.ge_u"),
        (0x60, "i8x16.abs"),
        (0x61, "i8x16.neg"),
        (0x76, "i8x16.min_s"),
        (0x78, "i8x16.max_s"),
        (0x80, "i16x8.abs"),
        (0x81, "i16x8.neg"),
        (0x97, "i16x8.min_u"),
        (0x99, "i16x8.max_u"),
        (0xa0, "i32x4.abs"),
        (0xa1, "i32x4.neg"),
        (0xb5, "i32x4.mul"),
        (0xb6, "i32x4.min_s"),
        (0xb7, "i32x4.min_u"),
        (0xb8, "i32x4.max_s"),
        (0xb9, "i32x4.max_u"),
        (0xc0, "i64x2.abs"),
        (0xc1, "i64x2.neg"),
        (0xd5, "i64x2.mul"),
        (0xd6, "i64x2.eq"),
        (0xd7, "i64x2.ne"),
        (0xd8, "i64x2.lt_s"),
        (0xd9, "i64x2.gt_s"),
        (0xda, "i64x2.le_s"),
        (0xdb, "i64x2.ge_s"),
        (0x4d, "v128.not"),
        (0x4e, "v128.and"),
        (0x4f, "v128.andnot"),
        (0x50, "v128.or"),
        (0x51, "v128.xor"),
        (0x52, "v128.bitselect"),
        (0x53, "v128.any_true"),
        (0x6e, "i8x16.add"),
        (0x6f, "i8x16.add_sat_s"),
        (0x70, "i8x16.add_sat_u"),
        (0x71, "i8x16.sub"),
        (0x72, "i8x16.sub_sat_s"),
        (0x73, "i8x16.sub_sat_u"),
        (0x77, "i8x16.min_u"),
        (0x79, "i8x16.max_u"),
        (0x7b, "i8x16.avgr_u"),
        (0x8e, "i16x8.add"),
        (0x8f, "i16x8.add_sat_s"),
        (0x90, "i16x8.add_sat_u"),
        (0x91, "i16x8.sub"),
        (0x92, "i16x8.sub_sat_s"),
        (0x93, "i16x8.sub_sat_u"),
        (0x95, "i16x8.mul"),
        (0x96, "i16x8.min_s"),
        (0x98, "i16x8.max_s"),
        (0x9b, "i16x8.avgr_u"),
        (0xae, "i32x4.add"),
        (0xb1, "i32x4.sub"),
        (0xce, "i64x2.add"),
        (0xd1, "i64x2.sub"),
    ];
    for (op, name) in ops {
        let result = if op == 0x53 { "i32" } else { "v128" };
        write!(
            wat,
            "(func (export \"{op}\") (param v128 v128 v128) (result {result}) "
        )
        .unwrap();
        for i in 0..simd::arity(op).unwrap() {
            write!(wat, "local.get {i} ").unwrap();
        }
        writeln!(wat, "{name})").unwrap();
    }
    wat
}

const SPECIALIZED_CHECKS: &str = r#"
    let mut count = 0;
    let mut x = 0xfedcba9876543210_0123456789abcdefu128;
    for id in 0..=0x110 {
        let name = id.to_string();
        if g.invoke128(&name, &[0, 0, 0]) == Err(Trap::UnknownExport) {
            continue;
        }
        count += 1;
        for i in 0..64 {
            let y = x.rotate_right(41);
            let z = !x.rotate_right(13);
            let input = if i == 0 { 0 } else { x };
            let expected = igata_guest::simd::eval(id, input, y, z, 0).unwrap();
            assert_eq!(g.invoke128(&name, &[input, y, z]), Ok(vec![expected]), "op {id:#x}");
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
        }
    }
    assert_eq!(count, 148);
"#;
