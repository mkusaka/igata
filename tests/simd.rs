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
    let dir = root.join("guest");
    let input = root.join("vectors.wat");
    let mut wat = include_str!("guests/vectors.wat")
        .trim_end()
        .strip_suffix(')')
        .unwrap()
        .to_owned();
    wat.push_str(&specialized_functions());
    wat.push(')');
    fs::write(&input, wat).unwrap();
    igata::generate(
        &input,
        &dir,
        &igata::Options {
            split_crates: 3,
            ..Default::default()
        },
    )
    .unwrap();
    let runner = include_str!("fixtures/vectors.in")
        .trim_end()
        .strip_suffix('}')
        .unwrap();
    fs::write(
        dir.join("src/main.rs"),
        format!("{runner}{SPECIALIZED_CHECKS}}}"),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--quiet", "-j1", "--offline", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .args(if cfg!(feature = "native-simd") {
                &["--features", "native-simd"][..]
            } else {
                &[]
            })
            .env("CARGO_PROFILE_DEV_PANIC", "abort")
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(root).unwrap();
}

fn specialized_functions() -> String {
    use std::fmt::Write;
    let mut wat = String::new();
    let ops = [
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
    for id in 0..256 {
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
    assert_eq!(count, 30);
"#;
