#![forbid(unsafe_code)]

use igata::{Trap, simd};
#[test]
fn scalar_simd_matches_v8() {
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
    use std::{fs, path::Path, process::Command};
    let dir = std::env::temp_dir().join(format!("igata-vector-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    igata::compile(Path::new("tests/guests/vectors.wat"), &dir).unwrap();
    fs::write(dir.join("src/main.rs"), include_str!("fixtures/vectors.in")).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--quiet", "-j1", "--offline", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_PROFILE_DEV_PANIC", "abort")
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}
