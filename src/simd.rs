//! Portable SIMD fallback. Lane 0 occupies the least significant bits.
use super::{Trap, binary, unary};

/// Numeric 0xfd subopcodes only. Constants and memory instructions are
/// lowered separately. Reserved encodings must never silently become no-ops.
pub fn arity(op: u32) -> Option<usize> {
    Some(match op {
        0x52 | 0x105..=0x10c | 0x113 => 3,
        0x0f..=0x16
        | 0x18..=0x19
        | 0x1b
        | 0x1d
        | 0x1f
        | 0x21
        | 0x4d
        | 0x53
        | 0x5e..=0x64
        | 0x67..=0x6a
        | 0x74..=0x75
        | 0x7a
        | 0x7c..=0x81
        | 0x83..=0x84
        | 0x87..=0x8a
        | 0x94
        | 0xa0..=0xa1
        | 0xa3..=0xa4
        | 0xa7..=0xaa
        | 0xc0..=0xc1
        | 0xc3..=0xc4
        | 0xc7..=0xca
        | 0xe0..=0xe1
        | 0xe3
        | 0xec..=0xed
        | 0xef
        | 0xf8..=0xff
        | 0x101..=0x104 => 1,
        0x0d..=0x0e
        | 0x17
        | 0x1a
        | 0x1c
        | 0x1e
        | 0x20
        | 0x22..=0x4c
        | 0x4e..=0x51
        | 0x65..=0x66
        | 0x6b..=0x73
        | 0x76..=0x79
        | 0x7b
        | 0x82
        | 0x85..=0x86
        | 0x8b..=0x93
        | 0x95..=0x99
        | 0x9b..=0x9f
        | 0xab..=0xae
        | 0xb1
        | 0xb5..=0xba
        | 0xbc..=0xbf
        | 0xcb..=0xce
        | 0xd1
        | 0xd5..=0xdf
        | 0xe4..=0xeb
        | 0xf0..=0xf7
        | 0x100
        | 0x10d..=0x112 => 2,
        _ => return None,
    })
}

#[inline]
fn mask(w: u32) -> u128 {
    (1u128 << w) - 1
}
#[inline]
fn lane(x: u128, i: u32, w: u32) -> u128 {
    (x >> (i * w)) & mask(w)
}
#[inline]
fn signed(x: u128, w: u32) -> i128 {
    ((x << (128 - w)) as i128) >> (128 - w)
}
#[inline]
fn sat(x: i128, w: u32, unsigned: bool) -> u128 {
    let half = 1i128 << (w - 1);
    if unsigned {
        x.clamp(0, 2 * half - 1) as u128
    } else {
        x.clamp(-half, half - 1) as u128
    }
}
#[inline]
fn pack(w: u32, mut f: impl FnMut(u32) -> u128) -> u128 {
    let mut out = 0;
    for i in 0..128 / w {
        out |= (f(i) & mask(w)) << (i * w);
    }
    out
}
#[inline]
fn truth(v: bool) -> u128 {
    0u128.wrapping_sub(v as u128)
}

fn integer(op: u32, a: u128, b: u128) -> u128 {
    let w = 8 << ((op - 0x60) / 32);
    let k = op & 31;
    let count = 128 / w;
    let shift = (b as u32) & (w - 1);
    match k {
        3 => return (0..count).all(|i| lane(a, i, w) != 0) as u128,
        4 => return (0..count).fold(0, |r, i| r | ((lane(a, i, w) >> (w - 1)) << i)),
        _ => {}
    }
    pack(w, |i| {
        let x = lane(a, i, w);
        let y = lane(b, i, w);
        let l = signed(x, w);
        let r = signed(y, w);
        match k {
            0 => l.unsigned_abs(),
            1 => x.wrapping_neg(),
            2 if w == 8 => x.count_ones() as u128,
            2 => sat((l * r + 0x4000) >> 15, 16, false),
            5 | 6 => {
                let from = if i < count / 2 { a } else { b };
                sat(signed(lane(from, i % (count / 2), 2 * w), 2 * w), w, k == 6)
            }
            7..=10 | 28..=31 => {
                let mode = if k < 11 { k - 7 } else { k - 28 };
                let index = i + count * (mode & 1);
                let extend = |v| {
                    let z = lane(v, index, w / 2);
                    if mode >= 2 {
                        z
                    } else {
                        signed(z, w / 2) as u128
                    }
                };
                if k < 11 {
                    extend(a)
                } else {
                    extend(a).wrapping_mul(extend(b))
                }
            }
            11 => x << shift,
            12 => (l >> shift) as u128,
            13 => x >> shift,
            14 => x + y,
            15 => sat(l + r, w, false),
            16 => sat((x + y) as i128, w, true),
            17 => x.wrapping_sub(y),
            18 => sat(l - r, w, false),
            19 => x.saturating_sub(y),
            21 => x * y,
            22 => l.min(r) as u128,
            23 => x.min(y),
            24 => l.max(r) as u128,
            25 => x.max(y),
            26 => (0..2)
                .map(|j| signed(lane(a, i * 2 + j, 16), 16) * signed(lane(b, i * 2 + j, 16), 16))
                .sum::<i128>() as u128,
            27 => (x + y).div_ceil(2),
            _ => 0, // arity rejects all reserved codes before dispatch.
        }
    })
}

fn comparison(op: u32, a: u128, b: u128) -> u128 {
    let (w, kind) = if op >= 0xd6 {
        (64, [0, 1, 2, 4, 6, 8][(op - 0xd6) as usize])
    } else {
        (8 << ((op - 0x23) / 10), (op - 0x23) % 10)
    };
    pack(w, |i| {
        let x = lane(a, i, w);
        let y = lane(b, i, w);
        let (l, r) = (signed(x, w), signed(y, w));
        truth(match kind {
            0 => x == y,
            1 => x != y,
            2 => l < r,
            3 => x < y,
            4 => l > r,
            5 => x > y,
            6 => l <= r,
            7 => x <= y,
            8 => l >= r,
            _ => x >= y,
        })
    })
}

pub fn eval(op: u32, a: u128, b: u128, c: u128, imm: u128) -> Result<u128, Trap> {
    let inputs = arity(op).ok_or(Trap::Unreachable)?;
    Ok(match op {
        0x0d => {
            let mut out = [0; 16];
            let (left, right) = (a.to_le_bytes(), b.to_le_bytes());
            for (dest, index) in out.iter_mut().zip(imm.to_le_bytes()) {
                *dest = match index {
                    0..=15 => left[index as usize],
                    16..=31 => right[index as usize - 16],
                    _ => return Err(Trap::Unreachable),
                };
            }
            u128::from_le_bytes(out)
        }
        0x0e | 0x100 => {
            let src = a.to_le_bytes();
            u128::from_le_bytes(
                b.to_le_bytes()
                    .map(|i| src.get(i as usize).copied().unwrap_or(0)),
            )
        }
        0x0f..=0x14 => pack([8, 16, 32, 64, 32, 64][(op - 0x0f) as usize], |_| a),
        0x15..=0x22 => {
            let w = match op {
                0x15..=0x17 => 8,
                0x18..=0x1a => 16,
                0x1b | 0x1c | 0x1f | 0x20 => 32,
                _ => 64,
            };
            if imm >= u128::from(128 / w) {
                return Err(Trap::Unreachable);
            }
            let i = imm as u32;
            if inputs == 2 {
                let shift = i * w;
                (a & !(mask(w) << shift)) | ((b & mask(w)) << shift)
            } else {
                let val = lane(a, i, w);
                if matches!(op, 0x15 | 0x18) {
                    signed(val, w) as u32 as u128
                } else {
                    val
                }
            }
        }
        0x23..=0x40 | 0xd6..=0xdb => comparison(op, a, b),
        0x4d => !a,
        0x4e => a & b,
        0x4f => a & !b,
        0x50 => a | b,
        0x51 => a ^ b,
        0x52 | 0x109..=0x10c => (a & c) | (b & !c),
        0x53 => (a != 0) as u128,
        0x7c..=0x7f => {
            let w = if op < 0x7e { 8 } else { 16 };
            pack(w * 2, |i| {
                let read = |j| {
                    let v = lane(a, j, w);
                    if op & 1 != 0 { v as i128 } else { signed(v, w) }
                };
                (read(i * 2) + read(i * 2 + 1)) as u128
            })
        }
        0x41..=0x4c | 0x5e..=0x5f | 0x67..=0x6a | 0x74 | 0x75 | 0x7a | 0x94 | 0xe0..=0xff => {
            floating(op, a, b)?
        }
        0x60..=0xdf => integer(op, a, b),
        0x101..=0x104 => floating([0xf8, 0xf9, 0xfc, 0xfd][(op - 0x101) as usize], a, b)?,
        0x105..=0x108 => {
            let w = if op < 0x107 { 32 } else { 64 };
            pack(w, |i| {
                let bits = |v| lane(v, i, w);
                if w == 32 {
                    let read = |v| f32::from_bits(bits(v) as u32);
                    let x = if op & 1 == 0 { -read(a) } else { read(a) };
                    x.mul_add(read(b), read(c)).to_bits() as u128
                } else {
                    let read = |v| f64::from_bits(bits(v) as u64);
                    let x = if op & 1 == 0 { -read(a) } else { read(a) };
                    x.mul_add(read(b), read(c)).to_bits() as u128
                }
            })
        }
        0x10d..=0x110 => floating([0xe8, 0xe9, 0xf4, 0xf5][(op - 0x10d) as usize], a, b)?,
        0x111 => integer(0x82, a, b),
        0x112 | 0x113 => {
            let n = if op == 0x112 { 2 } else { 4 };
            pack(n * 8, |i| {
                let sum = (0..n)
                    .map(|j| signed(lane(a, i * n + j, 8), 8) * signed(lane(b, i * n + j, 8), 8))
                    .sum::<i128>();
                let add = if n == 4 { lane(c, i, 32) } else { 0 };
                add.wrapping_add(sum as u128)
            })
        }
        _ => return Err(Trap::Unreachable),
    })
}

// Reuse scalar floating-point rules, including ties-to-even, signed zero,
// saturation and signaling NaNs. The pseudo-min/max instructions are ordered
// comparisons and always select an original bit pattern.
fn floating(op: u32, a: u128, b: u128) -> Result<u128, Trap> {
    let (input, output, scalar): (u32, u32, u8) = match op {
        0x41..=0x46 => (32, 32, 0x5b + (op - 0x41) as u8),
        0x47..=0x4c => (64, 64, 0x61 + (op - 0x47) as u8),
        0x5e => (64, 32, 0xb6),
        0x5f => (32, 64, 0xbb),
        0x67..=0x6a => (32, 32, 0x8d + (op - 0x67) as u8),
        0x74 => (64, 64, 0x9b),
        0x75 => (64, 64, 0x9c),
        0x7a => (64, 64, 0x9d),
        0x94 => (64, 64, 0x9e),
        0xe0 | 0xe1 => (32, 32, 0x8b + (op - 0xe0) as u8),
        0xe3..=0xe9 => (32, 32, 0x91 + (op - 0xe3) as u8),
        0xea | 0xeb => (32, 32, 0x5d + (op - 0xea) as u8),
        0xec | 0xed => (64, 64, 0x99 + (op - 0xec) as u8),
        0xef..=0xf5 => (64, 64, 0x9f + (op - 0xef) as u8),
        0xf6 | 0xf7 => (64, 64, 0x63 + (op - 0xf6) as u8),
        0xf8 => (32, 32, 0xc5),
        0xf9 => (32, 32, 0xc6),
        0xfa => (32, 32, 0xb2),
        0xfb => (32, 32, 0xb3),
        0xfc => (64, 32, 0xc7),
        0xfd => (64, 32, 0xc8),
        0xfe => (32, 64, 0xb7),
        0xff => (32, 64, 0xb8),
        _ => return Err(Trap::Unreachable),
    };
    let mut result = 0;
    for i in 0..128 / input.max(output) {
        let x = lane(a, i, input) as u64;
        let y = lane(b, i, input) as u64;
        let value = match op {
            0x41..=0x4c => truth(binary(scalar, x, y)? != 0),
            0xe4..=0xe9 | 0xf0..=0xf5 => binary(scalar, x, y)? as u128,
            0xea | 0xeb | 0xf6 | 0xf7 => {
                if binary(scalar, y, x)? != 0 {
                    y as u128
                } else {
                    x as u128
                }
            }
            _ => unary(scalar, x)? as u128,
        };
        result |= (value & mask(output)) << (i * output);
    }
    Ok(result)
}
