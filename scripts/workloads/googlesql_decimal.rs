//! Decimal coefficients are unsigned, least significant digit first.
//! Products and aggregate sums stay wide until the final rounding step.
#[path = "googlesql_decimal_math.rs"]
mod math;
use super::{ResultOf, Value};
use std::{cmp::Ordering, fmt, str::FromStr};
const MAX_BIG: &str =
    "57896044618658097711785492504343953926634992332820282019728792003956564819967";
const MIN_MAG: &str =
    "57896044618658097711785492504343953926634992332820282019728792003956564819968";
const RANGE: &str = "decimal out of range";
type Mag = Vec<u8>;
fn trim(x: &mut Mag) {
    while x.last() == Some(&0) {
        x.pop();
    }
}
fn cmp(a: &[u8], b: &[u8]) -> Ordering {
    a.len()
        .cmp(&b.len())
        .then_with(|| a.iter().rev().cmp(b.iter().rev()))
}
fn add(a: &mut Mag, b: &[u8]) {
    a.resize(a.len().max(b.len()), 0);
    let mut carry = 0;
    for (i, d) in a.iter_mut().enumerate() {
        let v = *d + b.get(i).copied().unwrap_or(0) + carry;
        *d = v % 10;
        carry = v / 10
    }
    if carry > 0 {
        a.push(carry)
    }
}
fn sub(a: &mut Mag, b: &[u8]) {
    let mut borrow = 0;
    for (i, d) in a.iter_mut().enumerate() {
        let v = 10 + *d - b.get(i).copied().unwrap_or(0) - borrow;
        *d = v % 10;
        borrow = u8::from(v < 10)
    }
    trim(a)
}
fn accumulate(a: &mut Mag, neg: &mut bool, b: &[u8], sign: bool) {
    if *neg == sign {
        add(a, b)
    } else if cmp(a, b).is_lt() {
        let mut t = b.to_vec();
        sub(&mut t, a);
        *a = t;
        *neg = sign
    } else {
        sub(a, b)
    }
}
fn mul(a: &[u8], b: &[u8]) -> Mag {
    let mut out = vec![0; a.len() + b.len()];
    for (i, x) in a.iter().enumerate() {
        let mut carry = 0;
        for (j, y) in b.iter().enumerate() {
            let v = out[i + j] + x * y + carry;
            out[i + j] = v % 10;
            carry = v / 10
        }
        out[i + b.len()] = carry
    }
    trim(&mut out);
    out
}
fn divide(a: &[u8], b: &[u8], round: bool) -> ResultOf<(Mag, Mag)> {
    if b.is_empty() {
        return Err("division by zero".into());
    }
    let mut q = vec![0; a.len()];
    let mut r = vec![];
    for (i, &d) in a.iter().enumerate().rev() {
        if !r.is_empty() || d != 0 {
            r.insert(0, d)
        }
        while !cmp(&r, b).is_lt() {
            sub(&mut r, b);
            q[i] += 1
        }
    }
    trim(&mut q);
    if round {
        let mut twice = r.clone();
        add(&mut twice, &r);
        if !cmp(&twice, b).is_lt() {
            add(&mut q, &[1])
        }
    }
    Ok((q, r))
}
fn shift(x: &mut Mag, n: usize) {
    if !x.is_empty() {
        x.splice(..0, std::iter::repeat_n(0, n));
    }
}
fn cut(x: &mut Mag, n: usize, round: bool, even: bool) {
    if n == 0 {
        return;
    }
    let inc = round
        && match x.get(n - 1) {
            Some(5) if even => {
                x.get(n).is_some_and(|v| v % 2 == 1) || x[..n - 1].iter().any(|&v| v != 0)
            }
            Some(&v) => v >= 5,
            None => false,
        };
    x.drain(..n.min(x.len()));
    if inc {
        add(x, &[1])
    }
}
fn scale(big: bool) -> usize {
    if big { 38 } else { 9 }
}
#[derive(Debug, Clone)]
pub struct Numeric {
    digits: Mag,
    negative: bool,
    big: bool,
}
impl Numeric {
    fn checked(mut digits: Mag, negative: bool, big: bool) -> ResultOf<Self> {
        trim(&mut digits);
        let max = if negative { MIN_MAG } else { MAX_BIG };
        if if big {
            digits.len() > 77
                || digits.len() == 77
                    && digits
                        .iter()
                        .rev()
                        .map(|&d| b'0' + d)
                        .cmp(max.bytes())
                        .is_gt()
        } else {
            digits.len() > 38
        } {
            return Err(RANGE.into());
        }
        Ok(Self {
            negative: negative && !digits.is_empty(),
            digits,
            big,
        })
    }
    pub(super) fn from_coefficient(bytes: &[u8], big: bool) -> ResultOf<Self> {
        if bytes.len() > if big { 32 } else { 16 } {
            return Err(RANGE.into());
        }
        let neg = bytes.last().is_some_and(|b| *b >= 128);
        let mut digits = vec![];
        for &byte in bytes.iter().rev() {
            let mut carry = usize::from(if neg { !byte } else { byte });
            for d in &mut digits {
                carry += usize::from(*d) * 256;
                *d = (carry % 10) as u8;
                carry /= 10;
            }
            while carry > 0 {
                digits.push((carry % 10) as u8);
                carry /= 10;
            }
        }
        if neg {
            add(&mut digits, &[1])
        }
        Self::checked(digits, neg, big)
    }
    pub fn big(&self) -> bool {
        self.big
    }
    pub fn int(&self) -> ResultOf<i64> {
        let mut d = self.digits.clone();
        cut(&mut d, scale(self.big), true, false);
        let mut n = 0i64;
        for v in d.into_iter().rev() {
            n = n
                .checked_mul(10)
                .and_then(|x| x.checked_add(if self.negative { -(v as i64) } else { v as i64 }))
                .ok_or(RANGE)?
        }
        Ok(n)
    }
    pub fn parse(s: &str, big: bool) -> ResultOf<Self> {
        let s = s.trim();
        let neg = s.starts_with('-');
        let s = s.strip_prefix(['-', '+']).unwrap_or(s);
        let (m, e) = if let Some((m, e)) = s.split_once(['e', 'E']) {
            (m, e.parse::<i64>().map_err(|_| "invalid decimal exponent")?)
        } else {
            (s, 0)
        };
        let (a, b) = m.split_once('.').unwrap_or((m, ""));
        if a.is_empty() && b.is_empty() || !a.bytes().chain(b.bytes()).all(|d| d.is_ascii_digit()) {
            return Err("invalid decimal".into());
        }
        let mut d: Mag = b
            .bytes()
            .rev()
            .chain(a.bytes().rev())
            .map(|v| v - b'0')
            .collect();
        trim(&mut d);
        let k = e.saturating_add(scale(big) as i64 - b.len() as i64);
        if k < 0 {
            cut(
                &mut d,
                usize::try_from(k.unsigned_abs()).unwrap_or(usize::MAX),
                true,
                false,
            )
        } else if !d.is_empty() {
            if k > 77 {
                return Err(RANGE.into());
            }
            shift(&mut d, k as usize)
        }
        Self::checked(d, neg, big)
    }
    fn wide(&self, big: bool) -> Mag {
        let mut d = self.digits.clone();
        shift(&mut d, scale(big) - scale(self.big));
        d
    }
}
impl FromStr for Numeric {
    type Err = String;
    fn from_str(s: &str) -> ResultOf<Self> {
        Self::parse(s, false)
    }
}
impl Ord for Numeric {
    fn cmp(&self, b: &Self) -> Ordering {
        b.negative.cmp(&self.negative).then_with(|| {
            let c = if self.big == b.big {
                cmp(&self.digits, &b.digits)
            } else {
                cmp(&self.wide(true), &b.wide(true))
            };
            if self.negative { c.reverse() } else { c }
        })
    }
}
impl PartialOrd for Numeric {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}
impl PartialEq for Numeric {
    fn eq(&self, b: &Self) -> bool {
        self.cmp(b).is_eq()
    }
}
impl Eq for Numeric {}
impl fmt::Display for Numeric {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.negative {
            write!(f, "-")?
        }
        let s = scale(self.big);
        let lo = self.digits.iter().position(|&x| x != 0).unwrap_or(s).min(s);
        for i in (lo..self.digits.len().max(s + 1)).rev() {
            if i + 1 == s {
                write!(f, ".")?
            }
            write!(f, "{}", self.digits.get(i).unwrap_or(&0))?
        }
        Ok(())
    }
}
fn loose(s: &str, big: bool) -> ResultOf<Numeric> {
    let mut prev = false;
    let mut space = false;
    let mut t = String::new();
    for c in s.chars() {
        if c.is_ascii_whitespace() {
            space = true;
            continue;
        }
        if prev && space && c.is_ascii_digit() {
            return Err("space between digits".into());
        }
        prev = c.is_ascii_digit();
        space = false;
        t.push(c)
    }
    if t.ends_with(['+', '-']) {
        let sign = t.pop().unwrap();
        t.insert(0, sign)
    }
    let (a, b) = t.split_at(t.find(['.', 'e', 'E']).unwrap_or(t.len()));
    if a.contains(',') && !a.bytes().any(|c| c.is_ascii_digit()) {
        return Err("invalid decimal".into());
    }
    Numeric::parse(&(a.replace(',', "") + b), big)
}
fn coerce(v: &Value, big: bool) -> ResultOf<Numeric> {
    match v {
        Value::Int(n) => Numeric::parse(&n.to_string(), big),
        Value::Numeric(n) => Ok(Numeric {
            digits: n.wide(big),
            negative: n.negative,
            big,
        }),
        _ => Err("expected decimal".into()),
    }
}
fn is_big(args: &[Value]) -> bool {
    args.iter()
        .any(|v| matches!(v,Value::Numeric(n) if n.big()))
}

#[derive(Default, Clone, Debug)]
pub(super) struct Total {
    d: Mag,
    negative: bool,
    big: bool,
    count: usize,
}
impl Total {
    pub(super) fn since(&self, previous: Option<&Self>) -> Self {
        let mut delta = self.clone();
        if let Some(old) = previous {
            accumulate(&mut delta.d, &mut delta.negative, &old.d, !old.negative);
            delta.count -= old.count;
        }
        delta
    }
    pub(super) fn bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.d.len()
    }
    pub(super) fn push(&mut self, v: &Value) -> ResultOf<()> {
        if matches!(v, Value::Null) {
            return Ok(());
        }
        if !self.big && matches!(v,Value::Numeric(n)if n.big()) {
            shift(&mut self.d, scale(true) - scale(false));
            self.big = true
        }
        let x = coerce(v, self.big)?;
        accumulate(&mut self.d, &mut self.negative, &x.digits, x.negative);
        self.count += 1;
        Ok(())
    }
    pub(super) fn finish(&self, name: &str) -> ResultOf<Value> {
        if self.count == 0 {
            return Ok(Value::Null);
        }
        let d = if name == "avg" {
            let count: Mag = self
                .count
                .to_string()
                .bytes()
                .rev()
                .map(|v| v - b'0')
                .collect();
            divide(&self.d, &count, true)?.0
        } else {
            self.d.clone()
        };
        Ok(Value::Numeric(Numeric::checked(
            d,
            self.negative,
            self.big,
        )?))
    }
}
pub(super) fn aggregate(name: &str, values: &[Value]) -> ResultOf<Value> {
    let mut total = Total::default();
    for v in values {
        total.push(v)?
    }
    total.finish(name)
}
pub(super) fn eval(name: &str, args: &[Value]) -> ResultOf<Value> {
    if let Some(op) = name.strip_prefix("safe_") {
        return Ok(
            calc(if op == "negate" { "unary_minus" } else { op }, args).unwrap_or(Value::Null)
        );
    }
    calc(name.trim_start_matches('$'), args)
}
// For a k-th root at scale s, solve x^k = coefficient * 10^((k-1)*s).
// Integer Newton iteration starts above the root. Compare against the
// exact half-unit boundary after convergence to avoid double rounding.
fn root(mut target: Mag, scale: usize, degree: u8) -> ResultOf<Mag> {
    if target.is_empty() {
        return Ok(target);
    }
    shift(&mut target, scale * usize::from(degree - 1));
    let mut x = vec![1];
    shift(&mut x, target.len().div_ceil(usize::from(degree)));
    loop {
        let denominator = if degree == 2 { x.clone() } else { mul(&x, &x) };
        let mut total = divide(&target, &denominator, false)?.0;
        add(&mut total, &mul(&x, &[degree - 1]));
        let next = divide(&total, &[degree], false)?.0;
        if !cmp(&next, &x).is_lt() {
            break;
        }
        x = next;
    }
    let mut mid = mul(&x, &[2]);
    add(&mut mid, &[1]);
    let mut bound = mul(&mid, &mid);
    if degree == 3 {
        bound = mul(&bound, &mid)
    }
    if !cmp(&mul(&target, &[1 << degree]), &bound).is_lt() {
        add(&mut x, &[1])
    }
    Ok(x)
}
fn calc(name: &str, args: &[Value]) -> ResultOf<Value> {
    if let [Value::Text(s)] = args
        && matches!(name, "parse_numeric" | "parse_bignumeric")
    {
        return loose(s, name == "parse_bignumeric").map(Value::Numeric);
    }
    if args.iter().any(|a| matches!(a, Value::Null)) {
        return Ok(Value::Null);
    }
    let big = is_big(args);
    let scale = scale(big);
    let a = coerce(args.first().ok_or("missing decimal argument")?, big)?;
    if matches!(name, "exp" | "ln" | "log" | "log10" | "pow") {
        return math::eval(name, a, args.get(1));
    }
    let mut d = a.digits;
    let mut neg = a.negative;
    match name {
        "radians" | "degrees" => {
            // Keep guard digits beyond both decimal ranges, rounding once
            // after multiplying the unscaled integer by the conversion ratio.
            let pi:Mag=b"31415926535897932384626433832795028841971693993751058209749445923078164062862089986280348253421170679".iter().rev().map(|n|n-b'0').collect();
            let mut half_turn = vec![0, 8, 1];
            shift(&mut half_turn, pi.len() - 1);
            let (p, q) = if name == "radians" {
                (&pi, &half_turn)
            } else {
                (&half_turn, &pi)
            };
            d = divide(&mul(&d, p), q, true)?.0;
        }
        "sqrt" if neg => return Err("negative square root".into()),
        "sqrt" | "cbrt" => d = root(d, scale, if name == "sqrt" { 2 } else { 3 })?,
        "abs" => neg = false,
        "sign" => {
            if !d.is_empty() {
                d = vec![1];
                shift(&mut d, scale)
            }
        }
        "unary_minus" => neg = !neg,
        "round" | "trunc" | "floor" | "ceil" | "ceiling" => {
            let places = match args.get(1) {
                Some(Value::Int(p)) => *p,
                None => 0,
                _ => return Err("invalid decimal places".into()),
            };
            let n = (scale as i64).saturating_sub(places).clamp(0, 78) as usize;
            let inc = match name {
                "ceil" | "ceiling" => !neg,
                "floor" => neg,
                _ => false,
            } && d.iter().take(n).any(|&x| x != 0);
            let even = matches!(args.get(2),Some(Value::Enum{name,..}|Value::Text(name))if name=="ROUND_HALF_EVEN");
            cut(&mut d, n, name == "round", even);
            if inc {
                add(&mut d, &[1])
            }
            shift(&mut d, n)
        }
        _ => {
            let b = coerce(args.get(1).ok_or("missing decimal operand")?, big)?;
            match name {
                "add" | "subtract" => accumulate(
                    &mut d,
                    &mut neg,
                    &b.digits,
                    b.negative ^ (name == "subtract"),
                ),
                "multiply" => {
                    neg ^= b.negative;
                    d = mul(&d, &b.digits);
                    cut(&mut d, scale, true, false)
                }
                "divide" => {
                    neg ^= b.negative;
                    shift(&mut d, scale);
                    d = divide(&d, &b.digits, true)?.0
                }
                "div" => {
                    neg ^= b.negative;
                    d = divide(&d, &b.digits, false)?.0;
                    shift(&mut d, scale)
                }
                "mod" => d = divide(&d, &b.digits, false)?.1,
                _ => return Err(format!("unsupported decimal function {name}")),
            }
        }
    }
    Numeric::checked(d, neg, big).map(Value::Numeric)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(s: &str) -> Value {
        Value::Numeric(s.parse().unwrap())
    }
    fn big(s: &str) -> Value {
        Value::Numeric(Numeric::parse(s, true).unwrap())
    }
    #[test]
    fn precision_and_quantization() {
        assert_eq!(n("1.23"), big("123e-2"));
        assert_eq!(n("-1.23"), big("-1.2300000000000000000000"));
        assert_eq!(n("-0.0000000005"), n("-1e-9"));
        assert_eq!(n("-1e-9999999"), n("0"));
        assert_eq!(
            eval("parse_numeric", &[Value::Text(" 1,2,,3,.45e+1 -".into())]),
            Ok(n("-1234.5"))
        );
        assert_eq!(
            Numeric::parse("-000000.00010", false).unwrap().to_string(),
            "-0.0001"
        );
        assert_eq!(
            Numeric::parse("-9223372036854775807.5", false)
                .unwrap()
                .int(),
            Ok(i64::MIN)
        );
        for s in ["1e29", "1e9223372036854775807", "+.", "1.0.0", "-1e", "NaN"] {
            assert!(Numeric::parse(s, false).is_err())
        }
    }
    #[test]
    fn wide_signed_bounds() {
        let max = big(&format!("{MAX_BIG}e-38"));
        let min = big(&format!("-{MIN_MAG}e-38"));
        assert_eq!(
            eval("safe_negate", std::slice::from_ref(&min)),
            Ok(Value::Null)
        );
        assert_eq!(eval("$add", &[min.clone(), max.clone()]), Ok(big("-1e-38")));
        assert_eq!(
            eval("safe_add", &[max.clone(), big("1e-38")]),
            Ok(Value::Null)
        );
        assert_eq!(
            aggregate("avg", &[max.clone(), max.clone()]),
            Ok(max.clone())
        );
        assert_eq!(
            aggregate("sum", &[max.clone(), max.clone(), min]),
            eval("$subtract", &[max, big("1e-38")])
        );
    }
    #[test]
    fn fixed_point_operators() {
        for (op, a, b, y) in [
            ("$multiply", "0.000000001", "-0.5", "-0.000000001"),
            ("$divide", "2", "3", "0.666666667"),
            ("mod", "-7.25", "-2", "-1.25"),
            ("div", "-7.25", "2", "-3"),
            ("safe_subtract", "0.3", "0.1", "0.2"),
        ] {
            assert_eq!(eval(op, &[n(a), n(b)]), Ok(n(y)))
        }
        assert_eq!(
            eval("$divide", &[big("1"), Value::Int(3)]),
            Ok(big("0.33333333333333333333333333333333333333"))
        );
        assert_eq!(eval("safe_divide", &[n("1"), n("0")]), Ok(Value::Null));
        assert_eq!(
            eval(
                "round",
                &[
                    n("-250"),
                    Value::Int(-2),
                    Value::Text("ROUND_HALF_EVEN".into())
                ]
            ),
            Ok(n("-200"))
        );
        assert_eq!(eval("floor", &[n("-0.0001")]), Ok(n("-1")));
        assert_eq!(eval("ceil", &[n("-0.0001")]), Ok(n("0")));
    }
}

// Products and signed moment sums are kept as wide decimal coefficients.
// Subtract the two terms before converting the result to floating point.
#[derive(Default)]
struct SignedSum {
    magnitude: Mag,
    negative: bool,
}
impl SignedSum {
    fn add(&mut self, n: &[u8], negative: bool) {
        accumulate(&mut self.magnitude, &mut self.negative, n, negative);
    }
    fn product(&mut self, x: &Numeric, y: &Numeric) {
        self.add(&mul(&x.digits, &y.digits), x.negative != y.negative)
    }
    fn central(&self, x: &Self, y: &Self, n: &[u8], scale: usize) -> f64 {
        let mut raw = mul(&self.magnitude, n);
        let mut neg = self.negative;
        accumulate(
            &mut raw,
            &mut neg,
            &mul(&x.magnitude, &y.magnitude),
            x.negative == y.negative,
        );
        if raw.is_empty() {
            return 0.0;
        }
        let value = raw.iter().rev().fold(0.0, |n, d| n * 10.0 + f64::from(*d))
            / 10.0_f64.powi((scale * 2) as i32);
        if neg { -value } else { value }
    }
}
#[derive(Default)]
pub(super) struct DecimalMoments {
    big: bool,
    x: SignedSum,
    y: SignedSum,
    xx: SignedSum,
    yy: SignedSum,
    xy: SignedSum,
}
fn coefficient(n: usize) -> Mag {
    n.to_string().bytes().rev().map(|b| b - b'0').collect()
}
impl DecimalMoments {
    pub(super) fn push(&mut self, x: &Numeric, y: Option<&Numeric>) {
        self.big = x.big;
        self.x.add(&x.digits, x.negative);
        self.xx.product(x, x);
        if let Some(y) = y {
            self.y.add(&y.digits, y.negative);
            self.yy.product(y, y);
            self.xy.product(x, y);
        }
    }
    pub(super) fn finish(&self, name: &str, count: i64) -> f64 {
        let n = coefficient(count as usize);
        let scale = scale(self.big);
        let divisor = (count * (count - i64::from(name.ends_with("_samp")))) as f64;
        let xx = self.xx.central(&self.x, &self.x, &n, scale);
        if name.starts_with("var_") {
            return xx / divisor;
        }
        if name.starts_with("stddev_") {
            return (xx / divisor).sqrt();
        }
        let xy = self.xy.central(&self.x, &self.y, &n, scale);
        if name == "corr" {
            xy / (xx * self.yy.central(&self.y, &self.y, &n, scale)).sqrt()
        } else {
            xy / divisor
        }
    }
}
impl Numeric {
    pub(super) fn rank(&self, len: usize) -> ResultOf<(usize, Self)> {
        if self.negative || *self > Self::parse("1", self.big)? {
            return Err("invalid percentile".into());
        }
        let mut digits = mul(&self.digits, &coefficient(len));
        let scale = scale(self.big);
        let integer = digits
            .iter()
            .skip(scale)
            .rev()
            .fold(0usize, |n, d| 10 * n + usize::from(*d));
        digits.truncate(scale);
        Ok((integer, Self::checked(digits, false, self.big)?))
    }
    pub(super) fn negative(&self) -> bool {
        self.negative
    }
    pub(super) fn zero(&self) -> bool {
        self.digits.is_empty()
    }
    pub(super) fn interpolate(&self, other: &Self, fraction: &Self) -> ResultOf<Self> {
        let big = self.big || other.big || fraction.big;
        let mut unit = vec![1];
        shift(&mut unit, scale(big));
        let f = fraction.wide(big);
        sub(&mut unit, &f);
        let mut result = mul(&self.wide(big), &unit);
        let mut negative = self.negative;
        accumulate(
            &mut result,
            &mut negative,
            &mul(&other.wide(big), &f),
            other.negative,
        );
        cut(&mut result, scale(big), true, false);
        Self::checked(result, negative, big)
    }
}
