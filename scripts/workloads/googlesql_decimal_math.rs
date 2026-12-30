//! Guard digits cover both the integer range and amplification of errors
//! near one by a BIGNUMERIC exponent or logarithm base.
use super::*;

const P: usize = 128;

fn unit() -> Mag {
    let mut d = vec![1];
    shift(&mut d, P);
    d
}

fn wide(n: &Numeric) -> Mag {
    let mut d = n.digits.clone();
    shift(&mut d, P - scale(n.big));
    d
}

fn product(a: &[u8], b: &[u8]) -> Mag {
    let mut d = mul(a, b);
    cut(&mut d, P, true, false);
    d
}

fn ratio(mut a: Mag, b: &[u8]) -> ResultOf<Mag> {
    shift(&mut a, P);
    Ok(divide(&a, b, true)?.0)
}

// Long division by the small integer denominators in the series.
fn small(d: &mut Mag, n: u32) {
    let mut r = 0;
    for b in d.iter_mut().rev() {
        r = r * 10 + u32::from(*b);
        *b = (r / n) as u8;
        r %= n;
    }
    trim(d);
    if r * 2 >= n {
        add(d, &[1]);
    }
}

fn exp(mut x: Mag, negative: bool) -> ResultOf<Mag> {
    if x.len() > P + 2 {
        return if negative {
            Ok(vec![])
        } else {
            Err(RANGE.into())
        };
    }
    // Taylor terms for x/1024 decrease by at least a factor of ten.
    small(&mut x, 1024);
    let mut sum = unit();
    let mut term = sum.clone();
    for n in 1..=P as u32 {
        term = product(&term, &x);
        small(&mut term, n);
        if term.is_empty() {
            break;
        }
        add(&mut sum, &term);
    }
    for _ in 0..10 {
        sum = product(&sum, &sum);
    }
    if negative {
        ratio(unit(), &sum)
    } else {
        Ok(sum)
    }
}

// ln(x) = 2 atanh((x-1)/(x+1)). Restrict x to [1, 2] so that
// the series argument is at most 1/3.
fn reduced(mut x: Mag) -> ResultOf<Mag> {
    let mut denominator = x.clone();
    let one = unit();
    sub(&mut x, &one);
    add(&mut denominator, &one);
    let mut term = ratio(x, &denominator)?;
    let square = product(&term, &term);
    let mut sum = term.clone();
    for n in 1..=2 * P as u32 {
        term = product(&term, &square);
        let mut part = term.clone();
        small(&mut part, 2 * n + 1);
        if part.is_empty() {
            break;
        }
        add(&mut sum, &part);
    }
    Ok(mul(&sum, &[2]))
}

fn ln(mut x: Mag) -> ResultOf<(Mag, bool)> {
    if x.is_empty() {
        return Err("logarithm of zero".into());
    }
    let one = unit();
    let two = mul(&one, &[2]);
    let mut k = 0i32;
    while cmp(&x, &one).is_lt() {
        x = mul(&x, &[2]);
        k -= 1;
    }
    while !cmp(&x, &two).is_lt() {
        small(&mut x, 2);
        k += 1;
    }
    let mut d = reduced(x)?;
    let mut sign = false;
    if k != 0 {
        static LN2: std::sync::OnceLock<ResultOf<Mag>> = std::sync::OnceLock::new();
        let ln2 = LN2
            .get_or_init(|| reduced(two))
            .as_ref()
            .map_err(Clone::clone)?;
        let n: Mag = k
            .unsigned_abs()
            .to_string()
            .bytes()
            .rev()
            .map(|c| c - b'0')
            .collect();
        accumulate(&mut d, &mut sign, &mul(ln2, &n), k < 0);
    }
    Ok((d, sign))
}

fn power(x: &Numeric, y: &Numeric) -> ResultOf<(Mag, bool)> {
    if y.digits.is_empty() {
        return Ok((unit(), false));
    }
    if x.digits.is_empty() {
        return if y.negative {
            Err("negative power of zero".into())
        } else {
            Ok((vec![], false))
        };
    }
    let s = scale(y.big);
    let whole = y.digits.iter().take(s).all(|&v| v == 0);
    if x.negative && !whole {
        return Err("fractional power of negative decimal".into());
    }
    let negative = x.negative && y.digits[s] % 2 == 1;
    let x = wide(x);
    // Integer powers avoid logarithms, preserving terminating decimal
    // halfway cases. Bound intermediate size even for huge exponents.
    if whole && let Ok(n) = y.int() {
        let mut exponent = n.unsigned_abs();
        let mut factor = x;
        let mut result = unit();
        while exponent > 0 {
            if exponent & 1 != 0 {
                result = product(&result, &factor);
            }
            if result.len() > P + 40 || factor.len() > P + 40 {
                return if n < 0 {
                    Ok((vec![], false))
                } else {
                    Err(RANGE.into())
                };
            }
            exponent >>= 1;
            if exponent > 0 {
                factor = product(&factor, &factor);
            }
        }
        if n < 0 {
            result = ratio(unit(), &result)?;
        }
        return Ok((result, negative));
    }
    let (l, sign) = ln(x)?;
    Ok((exp(product(&l, &wide(y)), sign ^ y.negative)?, negative))
}

pub(super) fn eval(name: &str, x: Numeric, arg: Option<&Value>) -> ResultOf<Value> {
    let big = x.big;
    let (mut digits, sign) = match name {
        "exp" => (exp(wide(&x), x.negative)?, false),
        "pow" => power(&x, &coerce(arg.ok_or("missing exponent")?, big)?)?,
        _ => {
            if x.negative {
                return Err("logarithm of negative decimal".into());
            }
            let (d, sign) = ln(wide(&x))?;
            let base = match (name, arg) {
                ("log10", _) => Some(Numeric::parse("10", big)?),
                ("log", Some(v)) => Some(coerce(v, big)?),
                _ => None,
            };
            if let Some(b) = base {
                if b.negative {
                    return Err("negative logarithm base".into());
                }
                let (denominator, neg) = ln(wide(&b))?;
                (ratio(d, &denominator)?, sign ^ neg)
            } else {
                (d, sign)
            }
        }
    };
    cut(&mut digits, P - scale(big), true, false);
    Numeric::checked(digits, sign, big).map(Value::Numeric)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn num(s: &str) -> Value {
        Value::Numeric(Numeric::parse(s, true).unwrap())
    }
    #[test]
    fn decimal_transcendentals() {
        for (op, x, y, expected) in [
            ("exp", "1", None, "2.71828182845904523536028747135266249776"),
            (
                "exp",
                "-1",
                None,
                "0.36787944117144232159552377016146086745",
            ),
            ("ln", "2", None, "0.69314718055994530941723212145817656808"),
            (
                "ln",
                "0.1",
                None,
                "-2.30258509299404568401799145468436420760",
            ),
            (
                "ln",
                "1.00000000000000000000000000000000000001",
                None,
                "1e-38",
            ),
            ("log10", "1e-38", None, "-38"),
            ("log", "8", Some("0.5"), "-3"),
            (
                "pow",
                "2",
                Some("0.5"),
                "1.41421356237309504880168872420969807857",
            ),
            ("pow", "-2", Some("-3"), "-0.125"),
            ("pow", "0", Some("0"), "1"),
            (
                "pow",
                "1.00000000000000000000000000000000000001",
                Some("1e38"),
                "2.71828182845904523536028747135266249774",
            ),
            ("pow", "10", Some("-1e38"), "0"),
        ] {
            let mut args = vec![num(x)];
            args.extend(y.map(num));
            assert_eq!(super::super::eval(op, &args), Ok(num(expected)), "{op} {x}");
        }
    }
    #[test]
    fn decimal_domains() {
        for (op, x, y) in [
            ("pow", "-1", "0.5"),
            ("pow", "0", "-1"),
            ("pow", "10", "39"),
            ("log", "1", "1"),
            ("log", "1", "0"),
            ("log", "0", "10"),
            ("ln", "-1", "0"),
            ("exp", "90", "0"),
        ] {
            assert!(
                super::super::eval(op, &[num(x), num(y)]).is_err(),
                "{op} {x}"
            );
        }
    }
}
