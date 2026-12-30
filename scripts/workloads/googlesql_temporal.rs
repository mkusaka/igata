//! Microsecond civil and absolute time, with pinned zoneinfo transitions.
use super::*;
use std::{fmt, str::FromStr};

#[path = "googlesql_format.rs"]
mod formatting;
#[path = "googlesql_interval.rs"]
mod interval;
#[path = "googlesql_range.rs"]
mod ranges;
pub use interval::SqlInterval;
pub(super) use interval::Total as IntervalTotal;
pub use ranges::SqlRange;
const SECOND: i64 = 1_000_000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const RANGE: &str = "temporal value out of range";
const DEFAULT: &str = "America/Los_Angeles";

static DATA: &[u8] = include_bytes!("zones.bin");
static INDEX: &[(&str, usize, usize, usize)] = include!("zones.rs");
pub(crate) fn zones() -> impl Iterator<Item = (&'static str, &'static [u8])> {
    INDEX
        .iter()
        .map(|&(name, start, len, _)| (name, &DATA[start..start + len]))
}

#[derive(Clone, Copy)]
enum Zone {
    Fixed(i64),
    Named(&'static [u8]),
}
impl Zone {
    fn find(name: &str) -> ResultOf<Self> {
        if matches!(name, "UTC" | "Z" | "Etc/UTC" | "GMT") {
            return Ok(Self::Fixed(0));
        }
        let offset = name.strip_prefix("UTC").unwrap_or(name);
        if offset.starts_with(['+', '-']) {
            let raw = &offset[1..];
            let (h, m) = if let Some(pair) = raw.split_once(':') {
                pair
            } else if raw.len() == 4 && raw.is_ascii() {
                raw.split_at(2)
            } else {
                (raw, "00")
            };
            let invalid = "invalid timezone offset";
            let hour = h.parse::<u8>().map_err(|_| invalid)?;
            let minute = m.parse::<u8>().map_err(|_| invalid)?;
            if hour > 14 || minute > 59 || hour == 14 && minute > 0 {
                return Err(invalid.into());
            }
            return Ok(Self::Fixed(
                (if offset.starts_with('-') { -1 } else { 1 })
                    * (i64::from(hour) * HOUR + i64::from(minute) * MINUTE),
            ));
        }
        let i = INDEX
            .binary_search_by_key(&name, |row| row.0)
            .map_err(|_| "unknown timezone")?;
        let (_, start, len, count) = INDEX[i];
        Ok(Self::Named(&DATA[start + len..start + len + count * 12]))
    }
    fn offset(self, t: i64) -> i64 {
        let Self::Named(data) = self else {
            let Self::Fixed(z) = self else { unreachable!() };
            return z;
        };
        let mut sec = t.div_euclid(SECOND);
        // Recurring zone rules repeat on the 400-year Gregorian cycle.
        if sec >= 16_725_225_600 {
            sec = 4_102_444_800 + (sec - 4_102_444_800).rem_euclid(146097 * 86400)
        }
        let records = data.as_chunks::<12>().0;
        let i = records
            .partition_point(|r| i64::from_le_bytes(r[..8].try_into().unwrap()) <= sec)
            .saturating_sub(1);
        i64::from(i32::from_le_bytes(records[i][8..].try_into().unwrap())) * SECOND
    }
    fn local(self, stamp: SqlTimestamp) -> ResultOf<CivilDateTime> {
        CivilDateTime::new(stamp.0 + self.offset(stamp.0))
    }
    fn instant(self, civil: CivilDateTime) -> ResultOf<SqlTimestamp> {
        // Prefer the earlier instant during a fold. In a gap apply the
        // previous offset, moving forward by the transition's duration.
        let before = self.offset(civil.0 - 2 * DAY);
        let guess = civil.0 - before;
        let after = self.offset(guess);
        let alternate = civil.0 - after;
        SqlTimestamp::new(if after == before || self.offset(alternate) != after {
            guess
        } else {
            alternate
        })
    }
    fn format(self, t: SqlTimestamp, colon: bool, short: bool) -> String {
        let z = self.offset(t.0) / MINUTE;
        let prefix = if z < 0 { '-' } else { '+' };
        let (h, m) = (z.abs() / 60, z.abs() % 60);
        if m == 0 && short {
            format!("{prefix}{h:02}")
        } else {
            format!("{prefix}{h:02}{}{m:02}", if colon { ":" } else { "" })
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct TimeOfDay(i64);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct CivilDateTime(i64);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct SqlTimestamp(i64);

fn digits(s: &str) -> ResultOf<i64> {
    if !s.bytes().all(|x| x.is_ascii_digit()) {
        return Err(RANGE.into());
    }
    s.parse().map_err(|_| RANGE.into())
}
fn fractional(s: &str) -> ResultOf<i64> {
    if s.len() > 6 {
        return Err("submicrosecond precision unsupported".into());
    }
    Ok(digits(s)? * 10_i64.pow(6 - s.len() as u32))
}
impl TimeOfDay {
    fn build(hour: i64, minute: i64, second: i64, micros: i64) -> ResultOf<Self> {
        if !(0..24).contains(&hour)
            || !(0..60).contains(&minute)
            || !(0..60).contains(&second)
            || !(0..SECOND).contains(&micros)
        {
            return Err(RANGE.into());
        }
        Ok(Self(
            hour * HOUR + minute * MINUTE + second * SECOND + micros,
        ))
    }
    pub(super) fn packed(n: u64) -> ResultOf<Self> {
        Self::build(
            ((n >> 32) & 31) as i64,
            ((n >> 26) & 63) as i64,
            ((n >> 20) & 63) as i64,
            (n & 0xfffff) as i64,
        )
    }
    pub fn micros(self) -> i64 {
        self.0
    }
}
impl CivilDateTime {
    fn new(n: i64) -> ResultOf<Self> {
        CivilDate::from_days(n.div_euclid(DAY))?;
        Ok(Self(n))
    }
    fn build(d: CivilDate, t: TimeOfDay) -> Self {
        Self(i64::from(d.days()) * DAY + t.0)
    }
    pub(super) fn packed(n: u64) -> ResultOf<Self> {
        let day = CivilDate::build(
            (n >> 46) as i64,
            ((n >> 42) & 15) as i64,
            ((n >> 37) & 31) as i64,
        )?;
        Ok(Self::build(day, TimeOfDay::packed(n)?))
    }
    pub fn date(self) -> CivilDate {
        CivilDate::from_days(self.0.div_euclid(DAY)).unwrap()
    }
    pub fn time(self) -> TimeOfDay {
        TimeOfDay(self.0.rem_euclid(DAY))
    }
}
impl SqlTimestamp {
    pub fn new(micros: i64) -> ResultOf<Self> {
        CivilDateTime::new(micros)?;
        Ok(Self(micros))
    }
    pub fn micros(self) -> i64 {
        self.0
    }
    fn parse(s: &str, zone: Option<&str>) -> ResultOf<Self> {
        let suffix = s.get(10..).ok_or(RANGE)?;
        let cut = if suffix.is_empty() {
            None
        } else {
            suffix
                .get(1..)
                .and_then(|s| s.find(['+', '-', ' ', 'Z']))
                .map(|i| i + 11)
        };
        let (dt, z) = if let Some(i) = cut {
            if zone.is_some() {
                return Err("timestamp already includes a timezone".into());
            }
            let (dt, z) = s.split_at(i);
            (dt, z.trim_start())
        } else {
            (s, zone.unwrap_or(DEFAULT))
        };
        Zone::find(z)?.instant(dt.parse()?)
    }
}
impl FromStr for TimeOfDay {
    type Err = String;
    fn from_str(s: &str) -> ResultOf<Self> {
        let (h, rest) = s.split_once(':').ok_or(RANGE)?;
        let (m, s) = rest.split_once(':').unwrap_or((rest, "0"));
        let (s, f) = if let Some((s, frac)) = s.split_once('.') {
            (s, fractional(frac)?)
        } else {
            (s, 0)
        };
        Self::build(digits(h)?, digits(m)?, digits(s)?, f)
    }
}
impl FromStr for CivilDateTime {
    type Err = String;
    fn from_str(s: &str) -> ResultOf<Self> {
        let (d, t) = s.split_once(['T', ' ']).unwrap_or((s, "00:00:00"));
        Ok(Self::build(d.parse()?, t.parse()?))
    }
}
impl FromStr for SqlTimestamp {
    type Err = String;
    fn from_str(s: &str) -> ResultOf<Self> {
        Self::parse(s, None)
    }
}
impl fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:02}:{:02}:{:02}",
            self.0 / HOUR,
            self.0 / MINUTE % 60,
            self.0 / SECOND % 60
        )?;
        let frac = self.0 % SECOND;
        if frac % 1000 != 0 {
            write!(f, ".{frac:06}")?
        } else if frac != 0 {
            write!(f, ".{:03}", frac / 1000)?
        }
        Ok(())
    }
}
impl fmt::Display for CivilDateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.date(), self.time())
    }
}
impl fmt::Display for SqlTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}+00", CivilDateTime(self.0))
    }
}

fn magnitude(part: &str) -> Option<i64> {
    Some(match part {
        "MICROSECOND" => 1,
        "MILLISECOND" => 1000,
        "SECOND" => SECOND,
        "MINUTE" => MINUTE,
        "HOUR" => HOUR,
        "DAY" => DAY,
        _ => return None,
    })
}
fn zone(args: &[Value]) -> ResultOf<Zone> {
    match args {
        [] => Zone::find(DEFAULT),
        [Text(z)] => Zone::find(z),
        _ => Err("expected timezone".into()),
    }
}
fn civil(v: &Value, z: Zone) -> ResultOf<CivilDateTime> {
    Ok(match v {
        Time(t) => CivilDateTime(t.0),
        DateTime(d) => *d,
        Date(d) => CivilDateTime::build(*d, TimeOfDay(0)),
        Timestamp(t) => z.local(*t)?,
        _ => return Err("expected temporal value".into()),
    })
}
pub(super) fn cast(v: &Value, ty: Type) -> ResultOf<Value> {
    if let Text(s) = v {
        return Ok(match ty {
            Type::Time => Time(s.parse()?),
            Type::DateTime => DateTime(s.parse()?),
            Type::Timestamp => Timestamp(s.parse()?),
            _ => return Err("unsupported temporal cast".into()),
        });
    }
    if let Timestamp(t) = v
        && ty == Type::Timestamp
    {
        return Ok(Timestamp(*t));
    }
    let z = Zone::find(DEFAULT)?;
    let dt = civil(v, z)?;
    Ok(match ty {
        Type::Date => Date(dt.date()),
        Type::Time => Time(dt.time()),
        Type::DateTime => DateTime(dt),
        Type::Timestamp => Timestamp(z.instant(dt)?),
        Type::String => Text(match v {
            Time(t) => t.to_string(),
            Timestamp(t) => format!("{dt}{}", z.format(*t, true, true)),
            _ => dt.to_string(),
        }),
        _ => return Err("unsupported temporal cast".into()),
    })
}

fn add(v: &Value, n: i64, id: i64, part: &str) -> ResultOf<Value> {
    if let Some(unit) = magnitude(part) {
        let delta = i128::from(n) * i128::from(unit);
        let shift = |v: i64| i64::try_from(i128::from(v) + delta).map_err(|_| RANGE);
        return Ok(match v {
            Time(t) => Time(TimeOfDay(
                (i128::from(t.0) + delta).rem_euclid(i128::from(DAY)) as i64,
            )),
            Timestamp(t) => Timestamp(SqlTimestamp::new(shift(t.0)?)?),
            DateTime(t) => DateTime(CivilDateTime::new(shift(t.0)?)?),
            Date(d) => Date(d.add(n, id)?),
            _ => return Err("invalid time interval".into()),
        });
    }
    let dt = civil(v, Zone::Fixed(0))?;
    Ok(DateTime(CivilDateTime::build(
        dt.date().add(n, id)?,
        dt.time(),
    )))
}
fn difference(a: &Value, b: &Value, id: i64, part: &str) -> ResultOf<Value> {
    let x = civil(a, Zone::Fixed(0))?;
    let y = civil(b, Zone::Fixed(0))?;
    Ok(Int(if let Some(unit) = magnitude(part) {
        if matches!(a, Timestamp(_)) {
            (x.0 - y.0) / unit
        } else {
            x.0.div_euclid(unit) - y.0.div_euclid(unit)
        }
    } else {
        x.date().diff(y.date(), id)?
    }))
}
fn truncate(v: &Value, id: i64, part: &str, z: Zone) -> ResultOf<Value> {
    let dt = civil(v, z)?;
    let rounded = if let Some(unit) = magnitude(part) {
        CivilDateTime::new(dt.0.div_euclid(unit) * unit)?
    } else {
        CivilDateTime::build(dt.date().truncate(id, false)?, TimeOfDay(0))
    };
    Ok(match v {
        Time(_) => Time(rounded.time()),
        Timestamp(t)
            if matches!(
                part,
                "HOUR" | "MINUTE" | "SECOND" | "MILLISECOND" | "MICROSECOND"
            ) =>
        {
            Timestamp(SqlTimestamp::new(t.0 - (dt.0 - rounded.0))?)
        }
        Timestamp(_) => Timestamp(z.instant(rounded)?),
        Date(_) => Date(rounded.date()),
        _ => DateTime(rounded),
    })
}

pub(super) fn supported(name: &str) -> bool {
    ranges::supported(name)
        || interval::supported(name)
        || matches!(
            name,
            "format_date"
                | "format_time"
                | "format_datetime"
                | "format_timestamp"
                | "parse_date"
                | "parse_time"
                | "parse_datetime"
                | "parse_timestamp"
                | "current_timestamp"
                | "current_date"
                | "current_time"
                | "current_datetime"
                | "timestamp"
                | "time"
                | "datetime"
                | "timestamp_from_unix_micros"
                | "timestamp_from_unix_millis"
                | "timestamp_from_unix_seconds"
                | "add_months"
                | "next_day"
                | "months_between"
                | "timestamp_micros"
                | "timestamp_millis"
                | "timestamp_seconds"
                | "unix_seconds"
                | "unix_millis"
                | "unix_micros"
                | "timestamp_add"
                | "datetime_add"
                | "time_add"
                | "timestamp_sub"
                | "datetime_sub"
                | "time_sub"
                | "timestamp_diff"
                | "datetime_diff"
                | "time_diff"
                | "timestamp_trunc"
                | "datetime_trunc"
                | "time_trunc"
                | "$extract_date"
                | "$extract_datetime"
                | "$extract_time"
                | "generate_timestamp_array"
        )
}
pub(super) fn handles(name: &str, a: &[Value]) -> bool {
    interval::handles(name, a)
        || supported(name)
        || matches!(
            name,
            "date"
                | "date_add"
                | "date_sub"
                | "date_diff"
                | "date_trunc"
                | "last_day"
                | "string"
                | "$extract"
        ) && matches!(a.first(), Some(Time(_) | DateTime(_) | Timestamp(_)))
}
fn factor(name: &str) -> i64 {
    if name.ends_with("micros") {
        1
    } else if name.ends_with("millis") {
        1000
    } else {
        SECOND
    }
}
pub(super) fn eval(name: &str, args: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    if ranges::supported(name) {
        return ranges::eval(name, args, db);
    }
    if interval::handles(name, args) {
        return interval::eval(name, args);
    }
    Ok(match (name, args) {
        (
            "format_date" | "format_time" | "format_datetime" | "format_timestamp",
            [Text(fmt), v, rest @ ..],
        ) => formatting::format(fmt, v, rest, db)?,
        ("parse_timestamp", [Text(fmt), Text(s), Int(precision), rest @ ..]) => {
            if !(0..=6).contains(precision) {
                return Err("timestamp precision exceeds microseconds".into());
            }
            let Timestamp(t) = formatting::parse(name, fmt, s, rest, db)? else {
                return Err("invalid timestamp".into());
            };
            let unit = 10_i64.pow((6 - *precision) as u32);
            if t.micros().rem_euclid(unit) != 0 {
                return Err("timestamp exceeds requested precision".into());
            }
            Timestamp(t)
        }
        (
            "parse_date" | "parse_time" | "parse_datetime" | "parse_timestamp",
            [Text(fmt), Text(s), rest @ ..],
        ) => formatting::parse(name, fmt, s, rest, db)?,
        ("current_timestamp" | "current_date" | "current_time" | "current_datetime", rest) => {
            let stamp = *db.now.get_or_init(|| {
                let elapsed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default();
                SqlTimestamp(elapsed.as_micros() as i64)
            });
            if name == "current_timestamp" {
                return Ok(Timestamp(stamp));
            }
            let local = zone(rest)?.local(stamp)?;
            match name {
                "current_date" => Date(local.date()),
                "current_time" => Time(local.time()),
                _ => DateTime(local),
            }
        }
        (
            "timestamp_from_unix_micros"
            | "timestamp_from_unix_millis"
            | "timestamp_from_unix_seconds",
            [Uint64(n)],
        ) => {
            let n = i64::try_from(*n).map_err(|_| RANGE)?;
            Timestamp(SqlTimestamp::new(
                n.checked_mul(factor(name)).ok_or(RANGE)?,
            )?)
        }
        (
            "timestamp_from_unix_micros"
            | "timestamp_from_unix_millis"
            | "timestamp_from_unix_seconds",
            [v @ Timestamp(_)],
        ) => v.clone(),
        ("add_months", [v, Int(n)]) => {
            let dt = civil(v, Zone::Fixed(0))?;
            let date = dt.date();
            let mut new = date.add(*n, 2)?;
            if date == date.truncate(2, true)? {
                new = new.truncate(2, true)?
            }
            match v {
                Date(_) => Date(new),
                _ => DateTime(CivilDateTime::build(new, dt.time())),
            }
        }
        ("next_day", [v, Text(day)]) => {
            let input = civil(v, Zone::Fixed(0))?.date();
            let day = day.trim().to_ascii_lowercase();
            let weekday = [
                "sunday",
                "monday",
                "tuesday",
                "wednesday",
                "thursday",
                "friday",
                "saturday",
            ]
            .iter()
            .position(|s| day.len() >= 2 && s.starts_with(&day))
            .ok_or("invalid weekday")?;
            let today = (input.days() as i64 + 4).rem_euclid(7);
            Date(input.add((weekday as i64 - today - 1).rem_euclid(7) + 1, 3)?)
        }
        ("months_between", [a, b]) => {
            let x = civil(a, Zone::Fixed(0))?;
            let y = civil(b, Zone::Fixed(0))?;
            let (from, to) = (x.date(), y.date());
            let (start, end) = (from.components().2, to.components().2);
            let months = from.diff(to, 2)? as f64;
            let fraction =
                if start == end || from == from.truncate(2, true)? && to == to.truncate(2, true)? {
                    0.0
                } else {
                    (f64::from(start - end) + (x.time().0 - y.time().0) as f64 / DAY as f64) / 31.0
                };
            number(months + fraction)?
        }
        (
            "timestamp_from_unix_micros"
            | "timestamp_from_unix_millis"
            | "timestamp_from_unix_seconds"
            | "timestamp_micros"
            | "timestamp_millis"
            | "timestamp_seconds",
            [Int(n)],
        ) => Timestamp(SqlTimestamp::new(
            n.checked_mul(factor(name)).ok_or(RANGE)?,
        )?),
        ("unix_seconds" | "unix_millis" | "unix_micros", [Timestamp(t)]) => {
            Int(t.0.div_euclid(factor(name)))
        }
        ("timestamp", [Text(s)]) => Timestamp(s.parse()?),
        ("timestamp", [Text(s), Text(z)]) => Timestamp(SqlTimestamp::parse(s, Some(z))?),
        ("timestamp", [Timestamp(t)]) => Timestamp(*t),
        ("timestamp", [v, rest @ ..]) => Timestamp(zone(rest)?.instant(civil(v, Zone::Fixed(0))?)?),
        ("string", [Timestamp(t), rest @ ..]) => {
            let z = zone(rest)?;
            Text(format!("{}{}", z.local(*t)?, z.format(*t, true, true)))
        }
        ("time", [Int(h), Int(m), Int(s)]) => Time(TimeOfDay::build(*h, *m, *s, 0)?),
        ("time", [Text(s)]) => Time(s.parse()?),
        ("datetime", [Text(s)]) => DateTime(s.parse()?),
        ("datetime", [Date(d), Time(t)]) => DateTime(CivilDateTime::build(*d, *t)),
        ("datetime", [Int(y), Int(m), Int(d), Int(h), Int(i), Int(s)]) => {
            DateTime(CivilDateTime::build(
                CivilDate::build(*y, *m, *d)?,
                TimeOfDay::build(*h, *i, *s, 0)?,
            ))
        }
        ("date" | "$extract_date", [v, rest @ ..]) => Date(civil(v, zone(rest)?)?.date()),
        ("datetime" | "$extract_datetime", [v, rest @ ..]) => DateTime(civil(v, zone(rest)?)?),
        ("time" | "$extract_time", [v, rest @ ..]) => Time(civil(v, zone(rest)?)?.time()),
        (
            "$extract",
            [
                v,
                Enum {
                    number: id,
                    name: part,
                },
                rest @ ..,
            ],
        ) => {
            let local = civil(v, zone(rest)?)?;
            let t = local.time().0;
            Int(match part.as_str() {
                "HOUR" => t / HOUR,
                "MINUTE" => t / MINUTE % 60,
                "SECOND" => t / SECOND % 60,
                "MILLISECOND" => t % SECOND / 1000,
                "MICROSECOND" => t % SECOND,
                _ => return local.date().extract(*id),
            })
        }
        (
            "time_add" | "datetime_add" | "timestamp_add" | "date_add" | "datetime_sub"
            | "time_sub" | "timestamp_sub" | "date_sub",
            [
                v,
                Int(n),
                Enum {
                    number: id,
                    name: part,
                },
            ],
        ) => add(
            v,
            if name == "time_sub" && *n == i64::MIN {
                // Remove whole days before negating the interval.
                let units_per_day = DAY / magnitude(part).ok_or(RANGE)?;
                -(*n % units_per_day)
            } else if name.ends_with("sub") {
                n.checked_neg().ok_or(RANGE)?
            } else {
                *n
            },
            *id,
            part,
        )?,
        (
            "time_diff" | "datetime_diff" | "timestamp_diff" | "date_diff",
            [
                a,
                b,
                Enum {
                    number: id,
                    name: part,
                },
            ],
        ) => difference(a, b, *id, part)?,
        (
            "time_trunc" | "datetime_trunc" | "timestamp_trunc" | "date_trunc",
            [
                v,
                Enum {
                    number: id,
                    name: part,
                },
                rest @ ..,
            ],
        ) => truncate(v, *id, part, zone(rest)?)?,
        ("last_day", [DateTime(d)]) => Date(d.date().truncate(2, true)?),
        ("last_day", [DateTime(d), Enum { number: id, .. }]) => Date(d.date().truncate(*id, true)?),
        (
            "generate_timestamp_array",
            [
                Timestamp(start),
                Timestamp(end),
                Int(n),
                Enum { name: part, .. },
            ],
        ) => {
            let step =
                i128::from(*n) * i128::from(magnitude(part).ok_or("invalid TIMESTAMP unit")?);
            if step == 0 {
                return Err("zero timestamp interval".into());
            }
            let distance = i128::from(end.0 - start.0);
            let count = if distance != 0 && distance.signum() != step.signum() {
                0
            } else {
                distance / step + 1
            };
            if count > 1_000_000 {
                return Err("timestamp array limit exceeded".into());
            }
            db.work(count as usize)?;
            Array(
                (0..count)
                    .map(|i| Timestamp(SqlTimestamp((i128::from(start.0) + step * i) as i64)))
                    .collect(),
            )
        }
        _ => return Err(format!("unsupported temporal call {name}")),
    })
}

#[test]
fn time_sub_wraps_minimum_int64_interval() -> ResultOf<()> {
    let input = Time("12:34:56.123456".parse()?);
    let mut db = Database::new(vec![Table {
        name: "time_offsets".into(),
        columns: vec![
            ("id".into(), Type::Int64),
            ("t".into(), Type::Time),
            ("n".into(), Type::Int64),
        ],
        rows: vec![
            vec![Int(1), input.clone(), Int(i64::MIN)],
            vec![Int(2), input.clone(), Int(i64::MIN + 1)],
            vec![Int(3), input, Null],
            vec![Int(4), Null, Int(i64::MIN)],
        ],
    }])?;
    let r = db.query(
        "SELECT TIME_SUB(t, INTERVAL n HOUR), TIME_SUB(t, INTERVAL n MINUTE),
           TIME_SUB(t, INTERVAL n SECOND), TIME_SUB(t, INTERVAL n MILLISECOND),
           TIME_SUB(t, INTERVAL n MICROSECOND)
         FROM time_offsets ORDER BY id",
    )?;
    let times = |row: [&str; 5]| -> ResultOf<Vec<Value>> {
        row.into_iter().map(|time| time.parse().map(Time)).collect()
    };
    assert_eq!(
        r.rows,
        [
            times([
                "20:34:56.123456",
                "06:42:56.123456",
                "04:05:04.123456",
                "19:47:51.931456",
                "16:35:50.899264",
            ])?,
            times([
                "19:34:56.123456",
                "06:41:56.123456",
                "04:05:03.123456",
                "19:47:51.930456",
                "16:35:50.899263",
            ])?,
            vec![Null; 5],
            vec![Null; 5],
        ]
    );
    Ok(())
}

#[test]
fn temporal_tz_and_ranges() -> ResultOf<()> {
    let t = |s: &str| s.parse::<SqlTimestamp>().map(|x| x.to_string());
    assert_eq!(t("1970-01-01 00:00:00")?, "1970-01-01 08:00:00+00");
    assert_eq!(
        t("2024-01-02 00:00:00 Asia/Tokyo")?,
        "2024-01-01 15:00:00+00"
    );
    assert_eq!(
        t("2024-03-10 02:30:00 America/Los_Angeles")?,
        "2024-03-10 10:30:00+00"
    );
    assert_eq!(
        t("2024-11-03 01:30:00 America/Los_Angeles")?,
        "2024-11-03 08:30:00+00"
    );
    assert_eq!(
        t("2924-06-30 00:00:00 Europe/Paris")?,
        "2924-06-29 22:00:00+00"
    );
    assert!(t("0001-01-01 00:00:00+01").is_err());
    assert!(t("2024-01-02 00:00:00 Antarctica/Invalid").is_err());
    assert!(zones().count() > 500);
    Ok(())
}
#[test]
fn temporal_guest_literals() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT TIMESTAMP '2001-02-03 04:05:06.789123+00', DATETIME '2001-02-03 04:05:06.789123', TIME '04:05:06.789123',UNIX_MICROS(TIMESTAMP '1969-12-31 23:59:59.999999+00'), UNIX_SECONDS(TIMESTAMP_MICROS(-1)), TIMESTAMP '2024-01-02 00:00:00 Asia/Tokyo'")?;
    assert_eq!(
        r.rows,
        [vec![
            Timestamp("2001-02-03 04:05:06.789123Z".parse()?),
            DateTime("2001-02-03 04:05:06.789123".parse()?),
            Time("04:05:06.789123".parse()?),
            Int(-1),
            Int(-1),
            Timestamp("2024-01-01 15:00:00Z".parse()?)
        ]]
    );
    Ok(())
}

#[test]
fn temporal_guest_arithmetic() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT DATETIME_ADD(DATETIME '2024-01-31 12:30:00',INTERVAL 1 MONTH),TIME_SUB(TIME '00:10:00',INTERVAL 15 MINUTE),TIME_DIFF(TIME '01:00:00',TIME '00:59:59',HOUR), EXTRACT(MICROSECOND FROM TIME '05:30:11.123456'), TIMESTAMP_DIFF(TIMESTAMP_MILLIS(500),TIMESTAMP_MILLIS(1800),SECOND), CURRENT_TIMESTAMP()=CURRENT_TIMESTAMP()")?;
    assert_eq!(
        r.rows,
        [vec![
            DateTime("2024-02-29 12:30:00".parse()?),
            Time("23:55:00".parse()?),
            Int(1),
            Int(123456),
            Int(-1),
            Bool(true)
        ]]
    );
    Ok(())
}
#[test]
fn temporal_guest_conversion() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TABLE t(i TIMESTAMP);INSERT t VALUES(TIMESTAMP '2024-03-10 10:30:00+00');SELECT TIME(i,'America/Los_Angeles'),TIMESTAMP_TRUNC(i,DAY,'America/Los_Angeles'),EXTRACT(HOUR FROM i AT TIME ZONE 'Asia/Tokyo'),STRING(i,'Asia/Kolkata'),ARRAY_LENGTH(GENERATE_TIMESTAMP_ARRAY(i,TIMESTAMP_ADD(i,INTERVAL 4 HOUR),INTERVAL 2 HOUR)) FROM t;")?;
    assert_eq!(
        r.rows,
        [vec![
            Time("03:30:00".parse()?),
            Timestamp("2024-03-10 08:00:00Z".parse()?),
            Int(19),
            Text("2024-03-10 16:00:00+05:30".into()),
            Int(3)
        ]]
    );
    Ok(())
}

#[test]
fn extra_dates_aliases() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ADD_MONTHS(DATE '2024-02-29',1),NEXT_DAY(DATE '1970-01-01','Thu'),MONTHS_BETWEEN(DATE '2024-02-29',DATE '2024-01-31'),TIMESTAMP_FROM_UNIX_MICROS(-1),TIMESTAMP_FROM_UNIX_SECONDS(TIMESTAMP_FROM_UNIX_MILLIS(1))")?;
    assert_eq!(
        r.rows,
        [vec![
            Date("2024-03-31".parse()?),
            Date("1970-01-08".parse()?),
            number(1.)?,
            Timestamp(SqlTimestamp::new(-1)?),
            Timestamp(SqlTimestamp::new(1000)?)
        ]]
    );
    Ok(())
}
#[test]
fn extra_dates_named_interval() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query(
        "SELECT MAKE_INTERVAL(month=>3),TO_SECONDS_INTERVAL(INTERVAL 1 DAY),DATE '2000-02-28'+1",
    )?;
    assert_eq!(
        r.rows,
        [vec![
            Interval(SqlInterval::new(3, 0, 0)?),
            Interval(SqlInterval::new(0, 0, DAY)?),
            Date("2000-02-29".parse()?)
        ]]
    );
    Ok(())
}
