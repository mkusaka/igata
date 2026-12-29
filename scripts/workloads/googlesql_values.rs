//! Orderable keys for finite doubles and civil dates.
use super::{ResultOf, Value, Value::*};
use std::{cmp::Ordering, fmt, str::FromStr};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Float64(f64);
impl Float64 {
    pub fn new(n: f64) -> ResultOf<Self> {
        if n.is_finite() {
            Ok(Self(n))
        } else {
            Err("non-finite DOUBLE".into())
        }
    }
    pub fn get(self) -> f64 {
        self.0
    }
}
// Non-finite doubles are rejected at every construction boundary.
impl Eq for Float64 {}
impl PartialOrd for Float64 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Float64 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.partial_cmp(&other.0).unwrap()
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
        Self::new(s.parse().map_err(|_| "invalid DOUBLE")?)
    }
}
pub(super) fn number(n: f64) -> ResultOf<Value> {
    Float64::new(n).map(Double)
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
