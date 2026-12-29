//! Directed rounding without changing the process floating-point environment.
use std::cmp::Ordering::{self, Equal, Greater, Less};

// Compare |a*b| with |c| exactly, even when the rounded product underflows.
// Nonzero significands occupy at most 53 bits, so their product fits in u128.
fn product(a: f64, b: f64, c: f64) -> Ordering {
    fn parts(x: f64) -> (u128, i32) {
        let u = x.to_bits();
        let exp = ((u >> 52) & 2047) as i32;
        let sig = (u & ((1 << 52) - 1)) | (((exp != 0) as u64) << 52);
        (sig as u128, exp.max(1) - 1075)
    }
    let (x, i) = parts(a);
    let (y, j) = parts(b);
    let (z, k) = parts(c);
    let p = x * y;
    if p == 0 || z == 0 {
        return p.cmp(&z);
    }
    let l = p.leading_zeros();
    let r = z.leading_zeros();
    (i + j - l as i32)
        .cmp(&(k - r as i32))
        .then_with(|| (p << l).cmp(&(z << r)))
}
fn sign(c: Ordering, neg: bool) -> Ordering {
    if neg { c.reverse() } else { c }
}

// Return the position of the exact result relative to the nearest result.
fn arithmetic(op: u32, a: f64, b: f64, r: f64) -> Ordering {
    if !a.is_finite() || (op != 0 && !b.is_finite()) || r.is_nan() || (op == 4 && b == 0.) {
        return Equal;
    }
    if r.is_infinite() {
        return sign(Less, r.is_sign_negative());
    }
    match op {
        0 => product(r, r, a).reverse(),
        1 | 2 => {
            let b = if op == 2 { -b } else { b };
            let s = a + b;
            // TwoSum recovers low bits lost to cancellation and exponent gaps.
            if s != r {
                return s.partial_cmp(&r).unwrap();
            }
            let v = s - a;
            let err = (a - (s - v)) + (b - v);
            err.partial_cmp(&0.).unwrap()
        }
        3 => sign(product(a, b, r), r.is_sign_negative()),
        _ => sign(product(r, b, a).reverse(), r.is_sign_negative()),
    }
}
pub fn eval(code: u32, x: u64, y: u64) -> u64 {
    let mode = (code - 128) / 20;
    let op = (code - 128) % 20;
    let single = op < 5 || (10..15).contains(&op);
    let from32 = |x: u64| f32::from_bits(x as u32) as f64;
    let nearest = |v: f64| if single { v as f32 as f64 } else { v };
    let (r, cmp) = if op < 10 {
        let a = if single { from32(x) } else { f64::from_bits(x) };
        let b = if single { from32(y) } else { f64::from_bits(y) };
        let k = op % 5;
        let r = nearest(match k {
            0 => a.sqrt(),
            1 => a + b,
            2 => a - b,
            3 => a * b,
            _ => a / b,
        });
        let zero = mode == 1
            && r == 0.
            && ((k == 1 && a == -b && a.is_sign_negative() != b.is_sign_negative())
                || (k == 2 && a == b && a.is_sign_negative() == b.is_sign_negative()));
        (if zero { -0. } else { r }, arithmetic(k, a, b, r))
    } else if op == 14 {
        let v = f64::from_bits(x);
        let r = nearest(v);
        (r, v.partial_cmp(&r).unwrap_or(Equal))
    } else if op == 19 {
        return from32(x).to_bits();
    } else {
        let n = match op % 5 {
            0 => x as i32 as i128,
            1 => x as u32 as i128,
            2 => x as i64 as i128,
            _ => x as i128,
        };
        let r = if single { n as f32 as f64 } else { n as f64 };
        (r, n.cmp(&(r as i128)))
    };
    let up = mode == 0 || (mode == 2 && r.is_sign_negative());
    let adjust = if up { cmp == Greater } else { cmp == Less };
    if single {
        let z = r as f32;
        (if !adjust {
            z
        } else if up {
            z.next_up()
        } else {
            z.next_down()
        })
        .to_bits() as u64
    } else {
        (if !adjust {
            r
        } else if up {
            r.next_up()
        } else {
            r.next_down()
        })
        .to_bits()
    }
}
