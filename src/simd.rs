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

// Use the target ABI's guaranteed vector features only. A build without the
// feature, including a target with disabled SSE2 or NEON, stays portable.
#[cfg(all(
    feature = "native-simd",
    target_endian = "little",
    any(
        all(target_arch = "x86_64", target_feature = "sse2"),
        all(target_arch = "aarch64", target_feature = "neon")
    )
))]
#[allow(unsafe_code)]
#[inline(always)]
fn native_integer(mut op: u32, mut a: u128, mut b: u128) -> Option<u128> {
    #[cfg(target_arch = "aarch64")]
    use core::arch::aarch64::*;
    #[cfg(target_arch = "x86_64")]
    use core::arch::x86_64::*;
    use core::mem::transmute;

    // SAFETY: Each conversion is between by-value 128-bit integers and
    // 128-bit integer vectors. Every bit pattern is valid in both directions.
    // Little-endian register lanes match Wasm. These register-only intrinsics
    // require exactly SSE2 or NEON, checked at compile time above.
    macro_rules! lanes {
        ($sse:ident, $neon:ident, $ty:ty) => {{
            #[cfg(target_arch = "x86_64")]
            let value = unsafe {
                transmute::<__m128i, u128>($sse(
                    transmute::<u128, __m128i>(a),
                    transmute::<u128, __m128i>(b),
                ))
            };
            #[cfg(target_arch = "aarch64")]
            let value = unsafe {
                transmute::<$ty, u128>($neon(transmute::<u128, $ty>(a), transmute::<u128, $ty>(b)))
            };
            value
        }};
    }

    // Return an all-ones lane for equality or signed greater-than. An
    // unsigned ordering becomes signed after toggling both sign bits.
    #[inline(always)]
    fn compare(bits: u32, a: u128, b: u128, equal: bool, unsigned: bool) -> u128 {
        let bias = if unsigned { sign_bits(bits) } else { 0 };
        let (a, b) = (a ^ bias, b ^ bias);
        // SAFETY: Only register values are used. The target guarantees SSE2.
        #[cfg(target_arch = "x86_64")]
        unsafe {
            let x = transmute::<u128, __m128i>(a);
            let y = transmute::<u128, __m128i>(b);
            let z = match (bits, equal) {
                (8, true) => _mm_cmpeq_epi8(x, y),
                (8, false) => _mm_cmpgt_epi8(x, y),
                (16, true) => _mm_cmpeq_epi16(x, y),
                (16, false) => _mm_cmpgt_epi16(x, y),
                (32, true) => _mm_cmpeq_epi32(x, y),
                (32, false) => _mm_cmpgt_epi32(x, y),
                // SSE2 has no 64-bit compare. Duplicate each upper/lower
                // half across both dwords. Lower halves compare unsigned.
                _ => {
                    let eq = _mm_cmpeq_epi32(x, y);
                    let hi = _mm_shuffle_epi32::<0xf5>(eq);
                    if equal {
                        _mm_and_si128(hi, _mm_shuffle_epi32::<0xa0>(eq))
                    } else {
                        let sign = _mm_set1_epi32(i32::MIN);
                        let lo = _mm_cmpgt_epi32(_mm_xor_si128(x, sign), _mm_xor_si128(y, sign));
                        let gt = _mm_shuffle_epi32::<0xf5>(_mm_cmpgt_epi32(x, y));
                        _mm_or_si128(gt, _mm_and_si128(hi, _mm_shuffle_epi32::<0xa0>(lo)))
                    }
                }
            };
            transmute::<__m128i, u128>(z)
        }
        // SAFETY: NEON is guaranteed. Mask results use unsigned lane types.
        #[cfg(target_arch = "aarch64")]
        unsafe {
            macro_rules! cmp {
                ($src:ty,$dst:ty,$eq:ident,$gt:ident) => {{
                    let x = transmute::<u128, $src>(a);
                    let y = transmute::<u128, $src>(b);
                    transmute::<$dst, u128>(if equal { $eq(x, y) } else { $gt(x, y) })
                }};
            }
            match bits {
                8 => cmp!(int8x16_t, uint8x16_t, vceqq_s8, vcgtq_s8),
                16 => cmp!(int16x8_t, uint16x8_t, vceqq_s16, vcgtq_s16),
                32 => cmp!(int32x4_t, uint32x4_t, vceqq_s32, vcgtq_s32),
                _ => cmp!(int64x2_t, uint64x2_t, vceqq_s64, vcgtq_s64),
            }
        }
    }

    #[inline(always)]
    fn multiply(long: bool, a: u128, b: u128) -> u128 {
        // SAFETY: These by-value conversions and operations use only SSE2.
        #[cfg(target_arch = "x86_64")]
        unsafe {
            let x = transmute::<u128, __m128i>(a);
            let y = transmute::<u128, __m128i>(b);
            let lo = _mm_mul_epu32(x, y);
            let xh = _mm_srli_epi64::<32>(x);
            let yh = _mm_srli_epi64::<32>(y);
            let result = if long {
                // The high×high term vanishes modulo 2^64.
                let cross = _mm_add_epi64(_mm_mul_epu32(xh, y), _mm_mul_epu32(x, yh));
                _mm_add_epi64(lo, _mm_slli_epi64::<32>(cross))
            } else {
                let hi = _mm_mul_epu32(xh, yh);
                _mm_or_si128(
                    _mm_and_si128(lo, _mm_set1_epi64x(u32::MAX as i64)),
                    _mm_slli_epi64::<32>(hi),
                )
            };
            transmute::<__m128i, u128>(result)
        }
        // SAFETY: The target guarantees NEON and the same lane ordering.
        #[cfg(target_arch = "aarch64")]
        unsafe {
            if !long {
                let x = transmute::<u128, uint32x4_t>(a);
                let y = transmute::<u128, uint32x4_t>(b);
                return transmute::<uint32x4_t, u128>(vmulq_u32(x, y));
            }
            let x = transmute::<u128, uint64x2_t>(a);
            let y = transmute::<u128, uint64x2_t>(b);
            let lo = vmull_u32(vmovn_u64(x), vmovn_u64(y));
            let cross = vadd_u32(
                vmul_u32(vmovn_u64(x), vshrn_n_u64::<32>(y)),
                vmul_u32(vmovn_u64(y), vshrn_n_u64::<32>(x)),
            );
            transmute::<uint64x2_t, u128>(vaddq_u64(lo, vshlq_n_u64::<32>(vmovl_u32(cross))))
        }
    }

    match op {
        0x23..=0x40 | 0xd6..=0xdb => {
            let (width, kind) = comparison_kind(op);
            let (x, y) = if matches!(kind, 2 | 3 | 8 | 9) {
                (b, a)
            } else {
                (a, b)
            };
            let bits = compare(width, x, y, kind < 2, kind > 1 && kind & 1 != 0);
            return Some(if kind == 1 || kind >= 6 { !bits } else { bits });
        }
        0x60 | 0x61 | 0x80 | 0x81 | 0xa0 | 0xa1 | 0xc0 | 0xc1 => {
            let sign = if op & 1 == 0 {
                compare(8 << ((op - 0x60) / 32), 0, a, false, false)
            } else {
                u128::MAX
            };
            // abs(x) = (x ^ sign) - sign. A constant all-ones mask negates.
            a ^= sign;
            b = sign;
            op = (op & !31) + 17;
        }
        0x76 | 0x78 | 0x97 | 0x99 | 0xb6..=0xb9 => {
            let width = 8 << ((op - 0x60) / 32);
            let greater = compare(width, a, b, false, op & 1 != 0);
            let choose_a = if op & 31 >= 24 { greater } else { !greater };
            return Some((a & choose_a) | (b & !choose_a));
        }
        0xb5 | 0xd5 => return Some(multiply(op == 0xd5, a, b)),
        _ => {}
    }
    Some(match op {
        0x6e => lanes!(_mm_add_epi8, vaddq_u8, uint8x16_t),
        0x6f => lanes!(_mm_adds_epi8, vqaddq_s8, int8x16_t),
        0x70 => lanes!(_mm_adds_epu8, vqaddq_u8, uint8x16_t),
        0x71 => lanes!(_mm_sub_epi8, vsubq_u8, uint8x16_t),
        0x72 => lanes!(_mm_subs_epi8, vqsubq_s8, int8x16_t),
        0x73 => lanes!(_mm_subs_epu8, vqsubq_u8, uint8x16_t),
        0x77 => lanes!(_mm_min_epu8, vminq_u8, uint8x16_t),
        0x79 => lanes!(_mm_max_epu8, vmaxq_u8, uint8x16_t),
        0x7b => lanes!(_mm_avg_epu8, vrhaddq_u8, uint8x16_t),
        0x8e => lanes!(_mm_add_epi16, vaddq_u16, uint16x8_t),
        0x8f => lanes!(_mm_adds_epi16, vqaddq_s16, int16x8_t),
        0x90 => lanes!(_mm_adds_epu16, vqaddq_u16, uint16x8_t),
        0x91 => lanes!(_mm_sub_epi16, vsubq_u16, uint16x8_t),
        0x92 => lanes!(_mm_subs_epi16, vqsubq_s16, int16x8_t),
        0x93 => lanes!(_mm_subs_epu16, vqsubq_u16, uint16x8_t),
        0x95 => lanes!(_mm_mullo_epi16, vmulq_u16, uint16x8_t),
        0x96 => lanes!(_mm_min_epi16, vminq_s16, int16x8_t),
        0x98 => lanes!(_mm_max_epi16, vmaxq_s16, int16x8_t),
        0x9b => lanes!(_mm_avg_epu16, vrhaddq_u16, uint16x8_t),
        0xae => lanes!(_mm_add_epi32, vaddq_u32, uint32x4_t),
        0xb1 => lanes!(_mm_sub_epi32, vsubq_u32, uint32x4_t),
        0xce => lanes!(_mm_add_epi64, vaddq_u64, uint64x2_t),
        0xd1 => lanes!(_mm_sub_epi64, vsubq_u64, uint64x2_t),
        _ => return None,
    })
}

pub(crate) const fn specialized(op: u32) -> bool {
    matches!(op,
        0x23..=0x40
        | 0x6e..=0x73
        | 0x76..=0x79
        | 0x7b
        | 0x8e..=0x93
        | 0x95..=0x99
        | 0x9b
        | 0xae
        | 0xb1
        | 0xb5..=0xb9
        | 0xce
        | 0xd1
        | 0xd5..=0xdb)
}

pub(crate) const fn specialized_unary(op: u32) -> bool {
    matches!(op, 0x60 | 0x61 | 0x80 | 0x81 | 0xa0 | 0xa1 | 0xc0 | 0xc1)
}

#[inline(always)]
pub fn unary_integer<const OP: u32>(a: u128) -> Result<u128, Trap> {
    if specialized_unary(OP) {
        Ok(integer(OP, a, 0))
    } else {
        Err(Trap::Unreachable)
    }
}

/// Specialize validated integer lane operations at generated call sites.
#[inline(always)]
pub fn binary_integer<const OP: u32>(a: u128, b: u128) -> Result<u128, Trap> {
    if specialized(OP) {
        Ok(integer(OP, a, b))
    } else {
        Err(Trap::Unreachable)
    }
}

#[inline(always)]
fn integer(op: u32, a: u128, b: u128) -> u128 {
    #[cfg(all(
        feature = "native-simd",
        target_endian = "little",
        any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "aarch64", target_feature = "neon")
        )
    ))]
    if let Some(result) = native_integer(op, a, b) {
        return result;
    }
    match op {
        0x6e | 0x71 | 0x8e | 0x91 | 0xae | 0xb1 | 0xce | 0xd1 => packed_wrapping(op, a, b),
        0x23..=0x40 | 0xd6..=0xdb => packed_compare(op, a, b),
        0x60 | 0x61 | 0x80 | 0x81 | 0xa0 | 0xa1 | 0xc0 | 0xc1 => {
            let sign = if op & 1 == 0 {
                let width = 8 << ((op - 0x60) / 32);
                expand_sign(a & sign_bits(width), width)
            } else {
                u128::MAX
            };
            packed_wrapping((op & !31) + 17, a ^ sign, sign)
        }
        0xb5 => packed_product::<32>(a, b),
        0xd5 => packed_product::<64>(a, b),
        _ => portable_integer(op, a, b),
    }
}

#[inline(always)]
fn packed_product<const WIDTH: u32>(a: u128, b: u128) -> u128 {
    let mut z = 0;
    for i in 0..128 / WIDTH {
        let xy = lane(a, i, WIDTH) * lane(b, i, WIDTH);
        z |= (xy & mask(WIDTH)) << (i * WIDTH);
    }
    z
}

#[inline(always)]
fn sign_bits(width: u32) -> u128 {
    (u128::MAX / mask(width)) << (width - 1)
}

// Input may contain only lane sign bits. Each subtraction is independent:
// nonzero lanes supply their own borrow and zero lanes subtract zero.
#[inline(always)]
fn expand_sign(sign: u128, width: u32) -> u128 {
    sign | (sign - (sign >> (width - 1)))
}

#[inline(always)]
fn packed_compare(op: u32, a: u128, b: u128) -> u128 {
    let (width, kind) = comparison_kind(op);
    let high = sign_bits(width);
    let different = a ^ b;
    let sign = if kind < 2 {
        // Adding the low-bit mask produces a sign bit for every nonzero
        // low part, without carrying across a lane boundary.
        let neq = (different | ((different & !high) + !high)) & high;
        if kind == 0 { high ^ neq } else { neq }
    } else {
        let (x, y) = if matches!(kind, 4..=7) {
            (b, a)
        } else {
            (a, b)
        };
        // The top bit guards against underflow. For unequal signs, ignore
        // the subtraction and choose the signed or unsigned ordering.
        let borrow = !((x | high) - (y & !high));
        let less = if kind & 1 == 0 { x } else { y };
        let lt = ((different & less) | (!different & borrow)) & high;
        if kind >= 6 { high ^ lt } else { lt }
    };
    expand_sign(sign, width)
}

#[test]
fn packed_comparisons_and_transforms_match_scalar_lanes() {
    let mut x = 0x8000_7fff_ffff_0001_0000_0000_8080_ffffu128;
    for op in 0..256 {
        if !(specialized(op) || specialized_unary(op)) {
            continue;
        }
        for i in 0..1024 {
            let y = match i % 6 {
                0 => 0,
                1 => u128::MAX,
                2 => x,
                3 => !x,
                4 => x.rotate_left(32),
                _ => x.rotate_left(11),
            };
            let expected = portable_integer(op, x, y);
            assert_eq!(integer(op, x, y), expected, "{op:#x} {i}");
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 7;
        }
    }
}

// Reserve the high bit in every lane to absorb carry (or supply borrow),
// then restore its parity. No carry can propagate into the next lane.
#[inline(always)]
fn packed_wrapping(op: u32, a: u128, b: u128) -> u128 {
    let high = match op {
        0x6e | 0x71 => u128::from_le_bytes([0x80; 16]),
        0x8e | 0x91 => 0x8000_8000_8000_8000_8000_8000_8000_8000,
        0xae | 0xb1 => 0x8000_0000_8000_0000_8000_0000_8000_0000,
        _ => 0x8000_0000_0000_0000_8000_0000_0000_0000,
    };
    if op & 31 == 14 {
        ((a & !high) + (b & !high)) ^ ((a ^ b) & high)
    } else {
        ((a | high) - (b & !high)) ^ (!(a ^ b) & high)
    }
}

#[test]
fn packed_lanes_agree_with_scalar_arithmetic() {
    for op in [0x6e, 0x71, 0x8e, 0x91, 0xae, 0xb1, 0xce, 0xd1] {
        let mut x = 0x35c39u128;
        for i in 0..2048 {
            x ^= x << 19;
            x ^= x >> 57;
            x ^= x << 31;
            let y = match i % 4 {
                0 => u128::MAX,
                1 => 0,
                2 => !x,
                _ => x.rotate_right(23),
            };
            assert_eq!(packed_wrapping(op, x, y), portable_integer(op, x, y));
        }
    }
}

fn portable_integer(op: u32, a: u128, b: u128) -> u128 {
    if matches!(op,0x23..=0x40|0xd6..=0xdb) {
        return comparison(op, a, b);
    }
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

#[inline(always)]
fn comparison_kind(op: u32) -> (u32, u32) {
    if op >= 0xd6 {
        (64, [0, 1, 2, 4, 6, 8][(op - 0xd6) as usize])
    } else {
        (8 << ((op - 0x23) / 10), (op - 0x23) % 10)
    }
}

fn comparison(op: u32, a: u128, b: u128) -> u128 {
    let (w, kind) = comparison_kind(op);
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
        0x23..=0x40 | 0xd6..=0xdb => integer(op, a, b),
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
#[inline(always)]
pub fn float_lanes<const OP: u32>(a: u128, b: u128) -> Result<u128, Trap> {
    let op = match OP {
        0x101..=0x104 => [0xf8, 0xf9, 0xfc, 0xfd][(OP - 0x101) as usize],
        0x10d..=0x110 => [0xe8, 0xe9, 0xf4, 0xf5][(OP - 0x10d) as usize],
        _ => OP,
    };
    floating(op, a, b)
}

#[inline(always)]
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

#[cfg(all(
    test,
    feature = "native-simd",
    target_endian = "little",
    any(
        all(target_arch = "x86_64", target_feature = "sse2"),
        all(target_arch = "aarch64", target_feature = "neon")
    )
))]
#[test]
fn hardware_lanes_match_portable() {
    let mut x = 0x1234_9876_ffff_0000_ff00_00ff_0080_7f81u128;
    let mut count = 0;
    for op in 0..=255 {
        if native_integer(op, 0, 0).is_none() {
            continue;
        }
        count += 1;
        assert!(specialized(op) || specialized_unary(op));
        assert_eq!(arity(op), Some(if specialized_unary(op) { 1 } else { 2 }));
        for i in 0..1024 {
            x ^= x << 19;
            x ^= x >> 57;
            x ^= x << 31;
            let y = match i % 8 {
                0 => 0,
                1 => u128::MAX,
                2 => !x,
                3 => x,
                _ => x.rotate_right(47),
            };
            let portable = portable_integer(op, x, y);
            assert_eq!(native_integer(op, x, y), Some(portable), "{op:#x}");
            assert_eq!(eval(op, x, y, 0, 0), Ok(portable), "{op:#x}");
        }
    }
    assert_eq!(count, 77);
}
