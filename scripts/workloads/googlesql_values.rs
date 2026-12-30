//! Orderable keys for IEEE doubles and civil dates.
use super::{ResultOf, Value, Value::*};
use std::{cmp::Ordering, fmt, str::FromStr};

#[derive(Clone, Copy, Debug)]
pub struct Float64(f64);
impl Float64 {
    pub fn new(n: f64) -> ResultOf<Self> {
        Ok(Self(n))
    }
    pub fn special(self) -> Option<&'static str> {
        if self.0.is_nan() {
            Some("NaN")
        } else if self.0 == f64::INFINITY {
            Some("Infinity")
        } else if self.0 == f64::NEG_INFINITY {
            Some("-Infinity")
        } else {
            None
        }
    }
    pub fn get(self) -> f64 {
        self.0
    }
}
// SQL predicates compare the raw numbers. Keys use grouping semantics.
impl PartialEq for Float64 {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0 || (self.0.is_nan() && other.0.is_nan())
    }
}
impl Eq for Float64 {}
impl PartialOrd for Float64 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Float64 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0
            .partial_cmp(&other.0)
            .unwrap_or_else(|| other.0.is_nan().cmp(&self.0.is_nan()))
    }
}
impl fmt::Display for Float64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
impl FromStr for Float64 {
    type Err = String;
    fn from_str(s: &str) -> ResultOf<Self> {
        let n: f64 = s.parse().map_err(|_| "invalid DOUBLE")?;
        if n.is_infinite()
            && !matches!(
                s.trim_start_matches(['+', '-'])
                    .to_ascii_lowercase()
                    .as_str(),
                "inf" | "infinity"
            )
        {
            return Err("DOUBLE overflow".into());
        }
        Self::new(n)
    }
}
pub(super) fn number(n: f64) -> ResultOf<Value> {
    if n.is_finite() {
        Ok(ieee(n))
    } else {
        Err("non-finite DOUBLE".into())
    }
}
pub(super) fn ieee(n: f64) -> Value {
    Double(Float64(n))
}
pub(super) fn nan(v: &Value) -> bool {
    matches!(v, Double(f)|Float32(f) if f.get().is_nan())
}
pub(super) fn arithmetic(n: f64, args: &[Value]) -> ResultOf<Value> {
    if args
        .iter()
        .any(|v| matches!(v,Double(f)|Float32(f) if !f.get().is_finite()))
    {
        Ok(ieee(n))
    } else {
        number(n)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CivilDate(i32);

// Number of days before January 1 relative to the Unix epoch.
fn january(year: i32) -> i32 {
    let n = year - 1;
    365 * n + n / 4 - n / 100 + n / 400 - 719162
}
fn months(year: i32) -> [i32; 12] {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    [
        31,
        28 + i32::from(leap),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ]
}

impl CivilDate {
    pub(super) fn build(year: i64, month: i64, day: i64) -> ResultOf<Self> {
        if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
            return Err("invalid DATE".into());
        }
        let lengths = months(year as i32);
        if !(1..=i64::from(lengths[month as usize - 1])).contains(&day) {
            return Err("invalid DATE".into());
        }
        Ok(Self(
            january(year as i32) + lengths[..month as usize - 1].iter().sum::<i32>() + day as i32
                - 1,
        ))
    }
    fn week_start(day: i32, first: i32) -> i32 {
        day - (day + 4 - first).rem_euclid(7)
    }
    fn iso_start(y: i32) -> i32 {
        Self::week_start(january(y) + 3, 1)
    }
    fn iso_year(self) -> i32 {
        let year = self.components().0;
        if self.0 < Self::iso_start(year) {
            year - 1
        } else if self.0 >= Self::iso_start(year + 1) {
            year + 1
        } else {
            year
        }
    }
    // Resolved literal enum values come from Value.enum_value(), not the
    // one-based method argument numbering used by the wasmify bindings.
    fn first(part: i64) -> i32 {
        if part == 14 {
            0
        } else if part == 18 {
            1
        } else {
            part as i32 - 18
        }
    }
    pub(super) fn add(self, n: i64, part: i64) -> ResultOf<Self> {
        if !(-4_000_000..=4_000_000).contains(&n) {
            return Err("DATE out of range".into());
        }
        let (year, month, day) = self.components();
        let k = match part {
            3 => return Self::from_days(i64::from(self.0) + n),
            14 => return Self::from_days(i64::from(self.0) + n * 7),
            1 => 12,
            2 => 1,
            6 => 3,
            _ => return Err("unsupported date interval".into()),
        };
        let total = i64::from(year * 12 + month - 1) + n * k;
        let y = total.div_euclid(12);
        let m = total.rem_euclid(12);
        Self::build(y, m + 1, i64::from(day.min(months(y as i32)[m as usize])))
    }
    pub(super) fn truncate(self, part: i64, last: bool) -> ResultOf<Self> {
        let (y, m, _) = self.components();
        match part {
            3 => Ok(self),
            1 | 2 | 6 => {
                let k = match part {
                    1 => 12,
                    2 => 1,
                    _ => 3,
                };
                let start = (m - 1) / k * k + 1;
                let month = if last { start + k - 1 } else { start };
                let day = if last {
                    months(y)[month as usize - 1]
                } else {
                    1
                };
                Self::build(y.into(), month.into(), day.into())
            }
            17 => Self::from_days(i64::from(
                Self::iso_start(self.iso_year() + i32::from(last)) - i32::from(last),
            )),
            14 | 18..=24 => Self::from_days(i64::from(
                Self::week_start(self.0, Self::first(part)) + 6 * i32::from(last),
            )),
            _ => Err("unsupported DATE truncation".into()),
        }
    }
    pub(super) fn diff(self, other: Self, part: i64) -> ResultOf<i64> {
        let key = |v: Self| -> ResultOf<i32> {
            let (y, m, _) = v.components();
            Ok(match part {
                1 => y,
                2 => 12 * y + m,
                3 => v.0,
                6 => 4 * y + (m - 1) / 3,
                17 => v.iso_year(),
                14 | 18..=24 => Self::week_start(v.0, Self::first(part)).div_euclid(7),
                _ => return Err("unsupported DATE difference".into()),
            })
        };
        Ok(i64::from(key(self)? - key(other)?))
    }

    pub fn from_days(days: i64) -> ResultOf<Self> {
        if !(i64::from(january(1))..i64::from(january(10000))).contains(&days) {
            return Err("DATE out of range".into());
        }
        Ok(Self(days as i32))
    }
    pub fn days(self) -> i32 {
        self.0
    }
    pub fn components(self) -> (i32, i32, i32) {
        let (mut y, mut hi) = (1, 10000);
        while y + 1 < hi {
            let mid = (y + hi) / 2;
            if january(mid) <= self.0 {
                y = mid
            } else {
                hi = mid
            }
        }
        let mut day = self.0 - january(y);
        for (month, len) in months(y).into_iter().enumerate() {
            if day < len {
                return (y, month as i32 + 1, day + 1);
            }
            day -= len;
        }
        unreachable!("valid calendar day")
    }
    pub(super) fn extract(self, part: i64) -> ResultOf<Value> {
        let (y, m, d) = self.components();
        let n = match part {
            1 => y,
            2 => m,
            3 => d,
            4 => (self.0 + 4).rem_euclid(7) + 1,
            5 => self.0 - january(y) + 1,
            6 => (m - 1) / 3 + 1,
            17 => self.iso_year(),
            18 => (self.0 - Self::iso_start(self.iso_year())) / 7 + 1,
            14 | 19..=24 => {
                let first = Self::week_start(january(y) + 6, Self::first(part));
                (self.0 - first).div_euclid(7) + 1
            }
            _ => return Err("unsupported EXTRACT field".into()),
        };
        Ok(Int(n.into()))
    }
}

impl FromStr for CivilDate {
    type Err = String;
    fn from_str(s: &str) -> ResultOf<Self> {
        let mut parts = s.split('-');
        let mut field = |n: usize| -> ResultOf<i32> {
            let p = parts.next().ok_or("invalid DATE")?;
            if p.len() != n || !p.bytes().all(|b| b.is_ascii_digit()) {
                return Err("invalid DATE".into());
            }
            p.parse().map_err(|_| "invalid DATE".into())
        };
        let (y, m, d) = (field(4)?, field(2)?, field(2)?);
        if parts.next().is_some()
            || y == 0
            || !(1..=12).contains(&m)
            || !(1..=months(y)[m as usize - 1]).contains(&d)
        {
            return Err("invalid DATE".into());
        }
        Ok(Self(
            january(y) + months(y)[..m as usize - 1].iter().sum::<i32>() + d - 1,
        ))
    }
}
impl fmt::Display for CivilDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.components();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

// SQL LIKE over Unicode scalar values. Backtracking uses only the most
// recent wildcard, so a pattern with many % markers cannot recurse.
pub(super) fn like(value: &str, pattern: &str) -> ResultOf<bool> {
    let text = value.chars().collect::<Vec<_>>();
    let mut tokens = vec![];
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        tokens.push(if c == '\\' {
            (chars.next().ok_or("invalid LIKE escape")?, false)
        } else {
            (c, true)
        });
    }
    let (mut i, mut j, mut retry) = (0, 0, None);
    while i < text.len() {
        match tokens.get(j) {
            Some(('%', true)) => {
                j += 1;
                retry = Some((i, j));
            }
            Some((c, wild)) if (*wild && *c == '_') || *c == text[i] => {
                i += 1;
                j += 1;
            }
            _ => {
                if let Some((pos, next)) = retry {
                    i = pos + 1;
                    j = next;
                    retry = Some((i, j));
                } else {
                    return Ok(false);
                }
            }
        }
    }
    Ok(tokens[j..].iter().all(|t| *t == ('%', true)))
}

pub(super) fn substring(s: &str, start: i64, len: Option<i64>) -> ResultOf<Value> {
    let start = if start < 0 {
        (s.chars().count() as i64 + start).max(0)
    } else {
        (start - 1).max(0)
    };
    let len = len.unwrap_or(i64::MAX);
    if len < 0 {
        return Err("negative substring length".into());
    }
    Ok(Text(
        s.chars()
            .skip(usize::try_from(start).unwrap_or(usize::MAX))
            .take(usize::try_from(len).unwrap_or(usize::MAX))
            .collect(),
    ))
}
