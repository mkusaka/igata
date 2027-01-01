use igata::half::*;
use std::{fs, process::Command};
#[test]
fn exhaustive_half_conversion() {
    for code in 0..=u16::MAX {
        let value = widen(code);
        if value.is_nan() {
            assert!(widen(narrow(value as f64)).is_nan())
        } else {
            assert_eq!(narrow(value.into()), code)
        }
    }
    assert_eq!(narrow(2f64.powi(-25)), 0);
    assert_eq!(narrow(1.0 + 2f64.powi(-11)), 0x3c00);
    assert_eq!(narrow(1.0 + 2f64.powi(-11) + 2f64.powi(-46)), 0x3c01);
    assert_eq!(narrow(65520.0), 0x7c00);
    assert_eq!(narrow(-0.0), 0x8000);
}

// Exact mathematical grid for nonnegative binary16 code points.
// 0x7c00 stands for the hypothetical next finite value, 65536, solely
// to locate the overflow midpoint above the largest finite value.
fn half_grid_point(code: u16) -> f64 {
    assert!(code <= 0x7c00);
    let exponent = i32::from(code >> 10);
    let fraction = u32::from(code & 0x03ff);
    if exponent == 0 {
        f64::from(fraction) * 2f64.powi(-24)
    } else {
        f64::from(1024 + fraction) * 2f64.powi(exponent - 25)
    }
}

#[test]
fn every_binary16_midpoint_at_f64_precision() {
    // Every interval between finite code points, including the finite-
    // infinity overflow threshold. One representable f64 on either side
    // rules out double-rounding through narrower intermediate precision.
    for lo in 0u16..=0x7bff {
        let hi = lo + 1;
        let midpoint = (half_grid_point(lo) + half_grid_point(hi)) / 2.0;
        let bits = midpoint.to_bits();
        let tie = if lo & 1 == 0 { lo } else { hi };
        for (candidate, expected) in [(bits - 1, lo), (bits, tie), (bits + 1, hi)] {
            let value = f64::from_bits(candidate);
            assert_eq!(narrow(value), expected, "positive midpoint {lo:#06x}");
            assert_eq!(
                narrow(-value),
                expected | 0x8000,
                "negative midpoint {lo:#06x}"
            );
        }
    }
}

#[test]
fn half_guest() {
    let dir = std::env::temp_dir().join(format!("igata-fp16-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("input.wasm");
    let dest = dir.join("crate");
    // Equal length placeholder keeps WAT as a readable fixture. Each
    // replacement below goes through Igata's binary reader and validator.
    let mut wat = String::from(
        r#"(module (memory 1)
        (func (export "memory") (param i32 f32) (result f32)
            local.get 0 local.get 1 f32.store offset=128
            local.get 0 f32.load offset=128)
        (func (export "padded") (param i32) (result f32)
            local.get 0 f32.load offset=129 nop nop nop nop nop nop nop nop)
        (func (export "plain") (param i32) (result f32)
            local.get 0 f32.load offset=128)
        (func (export "splat") (param f32) (result v128) local.get 0 f32x4.abs)
        (func (export "extract") (param v128) (result f32) local.get 0 f32x4.abs nop)
        (func (export "replace") (param v128 f32) (result v128) local.get 0 local.get 1 f32x4.abs nop)"#,
    );
    for op in 0x130..=0x14f {
        let args = match op {
            0x137..=0x144 => "local.get 1",
            0x14e..=0x14f => "local.get 1 local.get 2",
            _ => "",
        };
        wat += &format!(
            r#"(func (export "v{op}") (param v128 v128 v128) (result v128) local.get 0 {args} f32x4.abs)"#
        );
    }
    wat.push(')');
    let mut wasm = wat::parse_str(wat).unwrap();
    let mut ops = (0x120u32..=0x122).chain(0x130..=0x14f);
    let mut extract = 0;
    for i in 0..wasm.len() - 2 {
        if wasm[i..i + 3] == [0xfd, 0xe0, 1] {
            let op = ops.next().unwrap();
            wasm[i + 1] = (op & 127) as u8 | 128;
            wasm[i + 2] = 2;
            if matches!(op, 0x121 | 0x122) {
                wasm[i + 3] = 7;
                if op == 0x121 {
                    extract = i + 3;
                }
            }
        } else if wasm[i..].starts_with(&[0x38, 2, 128, 1]) {
            wasm[i..i + 4].copy_from_slice(&[0xfc, 0x31, 1, 1]);
        } else if wasm[i..].starts_with(&[0x2a, 2, 129, 1]) {
            wasm[i..i + 12].copy_from_slice(&[
                0xfc, 0xb0, 0x80, 0x80, 0x80, 0, 0x81, 0x80, 0x80, 0x80, 0, 1,
            ]);
        } else if wasm[i..].starts_with(&[0x2a, 2, 128, 1]) {
            wasm[i..i + 4].copy_from_slice(&[0xfc, 0x30, 1, 1]);
        }
    }
    assert_eq!(ops.next(), None);
    fs::write(&file, &wasm).unwrap();
    igata::generate(
        &file,
        &dest,
        &igata::Options {
            split_crates: 3,
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(dest.join("src/main.rs"), include_str!("fixtures/half.in")).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "-j1", "--quiet"])
            .current_dir(&dest)
            .status()
            .unwrap()
            .success()
    );
    wasm[extract] = 8;
    fs::write(&file, wasm).unwrap();
    assert!(igata::compile(&file, &dir.join("invalid")).is_err());
    fs::remove_dir_all(dir).unwrap();
}
