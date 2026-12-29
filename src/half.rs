//! IEEE 754 binary16 operations. Conversion rounds once, including f64 inputs.
use super::Trap;
pub fn widen(bits: u16) -> f32 {
    let sign = (bits as u32 & 0x8000) << 16;
    let exp = (bits >> 10) & 31;
    let frac = (bits & 1023) as u32;
    let abs = match exp {
        0 => ((frac as f32) * (1.0 / 16777216.0)).to_bits(),
        31 => 0x7f800000 | (frac << 13),
        _ => ((exp as u32 + 112) << 23) | (frac << 13),
    };
    f32::from_bits(sign | abs)
}
pub fn narrow(x: f64) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 48) & 0x8000) as u16;
    let e = ((b >> 52) & 2047) as i32 - 1023;
    let frac = b & ((1u64 << 52) - 1);
    if x.is_nan() {
        return sign | 0x7e00 | (frac >> 42) as u16;
    }
    if e > 15 {
        return sign | 0x7c00;
    }
    if e < -25 {
        return sign;
    }
    let mantissa = frac | (1u64 << 52);
    let shift = 42 + (-14 - e).max(0);
    let truncated = mantissa >> shift;
    let remainder = mantissa & ((1u64 << shift) - 1);
    let midpoint = 1u64 << (shift - 1);
    let up = remainder > midpoint || (remainder == midpoint && truncated & 1 == 1);
    let base = ((e + 14).max(0) as u16) << 10;
    sign | (base + truncated as u16 + u16::from(up))
}
pub fn eval(op: u32, lane: usize, x: u128, y: u128, z: u128) -> Result<u128, Trap> {
    let bits = |v: u128, i: usize| (v >> (16 * i)) as u16;
    let get = |v, i| widen(bits(v, i)) as f64;
    match op {
        0x120 => {
            return Ok(u128::from(narrow(f32::from_bits(x as u32) as f64)) * (u128::MAX / 65535));
        }
        0x121 if lane < 8 => return Ok(widen(bits(x, lane)).to_bits() as u128),
        0x122 if lane < 8 => {
            return Ok((x & !(65535u128 << (16 * lane)))
                | ((narrow(f32::from_bits(y as u32) as f64) as u128) << (16 * lane)));
        }
        0x14b => {
            return Ok((0..4).fold(0, |out, i| {
                out | ((widen(bits(x, i)).to_bits() as u128) << (32 * i))
            }));
        }
        _ => {}
    }
    let mut result = 0u128;
    for i in 0..8 {
        let a = get(x, i);
        let b = get(y, i);
        let mask = |cond: bool| if cond { u16::MAX } else { 0 };
        let word = match op {
            0x130 => bits(x, i) & 32767,
            0x131 => bits(x, i) ^ 32768,
            0x132 => narrow(a.sqrt()),
            0x133 => narrow(a.ceil()),
            0x134 => narrow(a.floor()),
            0x135 => narrow(a.trunc()),
            0x136 => narrow(a.round_ties_even()),
            0x137 => mask(a == b),
            0x138 => mask(a != b),
            0x139 => mask(a < b),
            0x13a => mask(a > b),
            0x13b => mask(a <= b),
            0x13c => mask(a >= b),
            0x13d => narrow(a + b),
            0x13e => narrow(a - b),
            0x13f => narrow(a * b),
            0x140 => narrow(a / b),
            0x141 | 0x142 if a.is_nan() || b.is_nan() => 0x7e00,
            0x141 if a == b => bits(x, i) | bits(y, i),
            0x142 if a == b => bits(x, i) & bits(y, i),
            0x141 | 0x143 => bits(if b < a { y } else { x }, i),
            0x142 | 0x144 => bits(if b > a { y } else { x }, i),
            0x145 => a as i16 as u16,
            0x146 => a as u16,
            0x147 => narrow(bits(x, i) as i16 as f64),
            0x148 => narrow(bits(x, i) as f64),
            0x149 if i < 4 => narrow(f32::from_bits((x >> (i * 32)) as u32) as f64),
            0x14a if i < 2 => narrow(f64::from_bits((x >> (i * 64)) as u64)),
            0x149 | 0x14a => 0,
            0x14c | 0x14d if a.is_nan() => return Err(Trap::InvalidConversionToInteger),
            0x14c if (-32768.0..32768.0).contains(&a.trunc()) => a as i16 as u16,
            0x14d if (0.0..65536.0).contains(&a.trunc()) => a as u16,
            0x14c | 0x14d => return Err(Trap::IntegerOverflow),
            0x14e => narrow(a.mul_add(b, get(z, i))),
            0x14f => narrow((-a).mul_add(b, get(z, i))),
            _ => return Err(Trap::Unreachable),
        };
        result |= (word as u128) << (16 * i);
    }
    Ok(result)
}
