//! Calendar months, civil days and clock time remain distinct.
use super::*;
use std::cmp::Ordering;
const LIMIT: &str = "interval out of range";
const D: i128 = DAY as i128;
#[derive(Clone, Copy, Debug, Default)]
pub struct SqlInterval {
    months: i64,
    days: i64,
    micros: i64,
}
impl SqlInterval {
    pub fn new(months: i64, days: i64, micros: i64) -> ResultOf<Self> {
        if months.unsigned_abs() > 120000
            || days.unsigned_abs() > 3660000
            || micros.unsigned_abs() > 3660000 * DAY as u64
        {
            return Err(LIMIT.into());
        }
        Ok(Self {
            months,
            days,
            micros,
        })
    }
    pub fn parts(self) -> (i64, i64, i64) {
        (self.months, self.days, self.micros)
    }
    fn checked(m: i128, d: i128, u: i128) -> ResultOf<Self> {
        let narrow = |x: i128| i64::try_from(x).map_err(|_| LIMIT);
        Self::new(narrow(m)?, narrow(d)?, narrow(u)?)
    }
    fn from_unit(n: i64, part: &str) -> ResultOf<Self> {
        let x = i128::from(n);
        match part {
            "YEAR" => Self::checked(x * 12, 0, 0),
            "QUARTER" => Self::checked(x * 3, 0, 0),
            "MONTH" => Self::new(n, 0, 0),
            "WEEK" => Self::checked(0, x * 7, 0),
            "DAY" => Self::new(0, n, 0),
            other => Self::checked(
                0,
                0,
                x * i128::from(magnitude(other).ok_or("invalid interval unit")?),
            ),
        }
    }
    fn total(self) -> i128 {
        (i128::from(self.months) * 30 + i128::from(self.days)) * D + i128::from(self.micros)
    }
    fn scale(self, n: i64) -> ResultOf<Self> {
        let k = i128::from(n);
        Self::checked(
            i128::from(self.months) * k,
            i128::from(self.days) * k,
            i128::from(self.micros) * k,
        )
    }
    fn justify(self, op: &str) -> ResultOf<Self> {
        let Self {
            months: m,
            days: d,
            micros: u,
        } = self;
        match op {
            "justify_hours" => {
                let n = d * DAY + u;
                Self::new(m, n / DAY, n % DAY)
            }
            "justify_days" => {
                let n = m * 30 + d;
                Self::new(n / 30, n % 30, u)
            }
            "to_seconds_interval" => Self::checked(0, 0, self.total()),
            _ => {
                let n = self.total();
                Self::checked(n / D / 30, n / D % 30, n % D)
            }
        }
    }
    fn extract(self, part: &str) -> ResultOf<i64> {
        Ok(match part {
            "YEAR" => self.months / 12,
            "MONTH" => self.months % 12,
            "DAY" => self.days,
            "HOUR" => self.micros / HOUR,
            "MINUTE" => self.micros / MINUTE % 60,
            "SECOND" => self.micros / SECOND % 60,
            "MILLISECOND" => self.micros % SECOND / 1000,
            "MICROSECOND" => self.micros % SECOND,
            _ => return Err("invalid interval part".into()),
        })
    }
}
impl Ord for SqlInterval {
    fn cmp(&self, b: &Self) -> Ordering {
        self.total().cmp(&b.total())
    }
}
impl PartialOrd for SqlInterval {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}
impl PartialEq for SqlInterval {
    fn eq(&self, b: &Self) -> bool {
        self.total() == b.total()
    }
}
impl Eq for SqlInterval {}
impl fmt::Display for SqlInterval {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = |n| if n < 0 { "-" } else { "" };
        let m = self.months.abs();
        let t = self.micros.abs();
        write!(
            f,
            "{}{}-{} {} {}{}:{}:{}",
            sign(self.months),
            m / 12,
            m % 12,
            self.days,
            sign(self.micros),
            t / HOUR,
            t / MINUTE % 60,
            t / SECOND % 60
        )?;
        let sub = t % SECOND;
        if sub % 1000 != 0 {
            write!(f, ".{sub:06}")?
        } else if sub != 0 {
            write!(f, ".{:03}", sub / 1000)?
        }
        Ok(())
    }
}
impl FromStr for SqlInterval {
    type Err = String;
    fn from_str(text: &str) -> ResultOf<Self> {
        let mut fields = text.split_whitespace();
        let mut next = || {
            fields
                .next()
                .ok_or("expected YEAR-MONTH DAY HOUR:MINUTE:SECOND")
        };
        let ym = next()?;
        let day = next()?.parse().map_err(|_| LIMIT)?;
        let time = next()?;
        if fields.next().is_some() {
            return Err(LIMIT.into());
        }
        let sign = |s: &str| if s.starts_with('-') { -1i128 } else { 1 };
        let (y, m) = ym
            .trim_start_matches(['-', '+'])
            .split_once('-')
            .ok_or(LIMIT)?;
        let (h, t) = time
            .trim_start_matches(['-', '+'])
            .split_once(':')
            .ok_or(LIMIT)?;
        let (mm, ss) = t.split_once(':').ok_or(LIMIT)?;
        let (sec, frac) = match ss.split_once('.') {
            Some((s, f)) => (s, fractional(f)?),
            None => (ss, 0),
        };
        let n = |s| digits(s).map(i128::from);
        Self::checked(
            sign(ym) * (n(y)? * 12 + n(m)?),
            day,
            sign(time)
                * (n(h)? * HOUR as i128
                    + n(mm)? * MINUTE as i128
                    + n(sec)? * SECOND as i128
                    + i128::from(frac)),
        )
    }
}
#[derive(Default, Clone, Copy)]
pub(crate) struct Total(i128, i128, i128);
impl Total {
    pub(crate) fn since(self, previous: Option<&Self>) -> Self {
        let p = previous.copied().unwrap_or_default();
        Self(self.0 - p.0, self.1 - p.1, self.2 - p.2)
    }
    pub(crate) fn push(&mut self, v: SqlInterval) {
        self.0 += i128::from(v.months);
        self.1 += i128::from(v.days);
        self.2 += i128::from(v.micros);
    }
    pub(crate) fn divide(&self, n: i64) -> ResultOf<Value> {
        if n == 0 {
            return Err("division by zero".into());
        }
        let n = i128::from(n);
        let days = self.1 + (self.0 % n) * 30;
        let micros = self.2 + (days % n) * D;
        SqlInterval::checked(self.0 / n, days / n, micros / n).map(Interval)
    }
}
pub(super) fn shift(v: &Value, step: SqlInterval) -> ResultOf<Value> {
    if let Timestamp(t) = v {
        if step.months != 0 {
            return Err("timestamp interval cannot include months".into());
        }
        let delta = step.days * DAY + step.micros;
        return SqlTimestamp::new(t.0 + delta).map(Timestamp);
    }
    let dt = civil(v, Zone::Fixed(0))?;
    // Validate the calendar steps before applying the clock component.
    let date = dt.date().add(step.months, 2)?.add(step.days, 3)?;
    CivilDateTime::new(CivilDateTime::build(date, dt.time()).0 + step.micros).map(DateTime)
}
fn bucket(v: &Value, width: SqlInterval, origin: Option<&Value>) -> ResultOf<Value> {
    let start = match origin {
        None => CivilDateTime::build(CivilDate::build(1950, 1, 1)?, TimeOfDay(0)),
        Some(o) => civil(o, Zone::Fixed(0))?,
    };
    let t = civil(v, Zone::Fixed(0))?;
    let SqlInterval {
        months,
        days,
        micros,
    } = width;
    let result = if months > 0 && days == 0 && micros == 0 && !matches!(v, Timestamp(_)) {
        let (date, origin_date) = (t.date(), start.date());
        let delta = date.diff(origin_date, 2)?;
        let mut n = delta.div_euclid(months) * months;
        if delta == n {
            let origin_day = origin_date.components().2;
            // Compare days before clamping a boundary to a shorter month.
            // Month ends compare as equal when the origin is also a month end.
            let day = if origin_date == origin_date.truncate(2, true)?
                && date == date.truncate(2, true)?
            {
                origin_day
            } else {
                date.components().2
            };
            if (day, t.time()) < (origin_day, start.time()) {
                n -= months;
            }
        }
        CivilDateTime::build(origin_date.add(n, 2)?, start.time())
    } else {
        let size = days * DAY + micros;
        if months != 0
            || days < 0
            || micros < 0
            || days != 0 && micros != 0
            || size == 0
            || matches!(v, Date(_)) && micros != 0
        {
            return Err("invalid bucket width".into());
        }
        CivilDateTime::new(t.0 - (t.0 - start.0).rem_euclid(size))?
    };
    Ok(match v {
        Date(_) => Date(result.date()),
        Timestamp(_) => Timestamp(SqlTimestamp::new(result.0)?),
        _ => DateTime(result),
    })
}
pub(super) fn supported(name: &str) -> bool {
    matches!(
        name,
        "$interval"
            | "make_interval"
            | "justify_hours"
            | "justify_days"
            | "justify_interval"
            | "to_seconds_interval"
            | "date_bucket"
            | "datetime_bucket"
            | "timestamp_bucket"
    )
}
pub(super) fn handles(name: &str, a: &[Value]) -> bool {
    supported(name)
        || matches!(
            name,
            "$add" | "$subtract" | "$multiply" | "$divide" | "$unary_minus" | "$extract"
        ) && (a.iter().any(|v| matches!(v, Interval(_)))
            || matches!(
                a,
                [Date(_), Int(_)]
                    | [Int(_), Date(_)]
                    | [Date(_), Date(_)]
                    | [DateTime(_), DateTime(_)]
                    | [Time(_), Time(_)]
                    | [Timestamp(_), Timestamp(_)]
            ))
}
pub(super) fn eval(name: &str, a: &[Value]) -> ResultOf<Value> {
    let result = match (name, a) {
        ("$interval", [Int(n), Enum { name: part, .. }]) => SqlInterval::from_unit(*n, part)?,
        ("make_interval", [Int(y), Int(m), Int(d), Int(h), Int(min), Int(s)]) => {
            SqlInterval::checked(
                i128::from(*y) * 12 + i128::from(*m),
                i128::from(*d),
                i128::from(*h) * HOUR as i128
                    + i128::from(*min) * MINUTE as i128
                    + i128::from(*s) * SECOND as i128,
            )?
        }
        ("$extract", [Interval(v), Enum { name: part, .. }]) => return v.extract(part).map(Int),
        ("$unary_minus", [Interval(v)]) => v.scale(-1)?,
        ("$multiply", [Interval(v), Int(n)] | [Int(n), Interval(v)]) => v.scale(*n)?,
        ("$multiply", [Interval(v), Double(n)] | [Double(n), Interval(v)]) => {
            let k = n.get();
            let months = v.months as f64 * k;
            let days = v.days as f64 * k + months.fract() * 30.;
            let micros = v.micros as f64 * k + days.fract() * DAY as f64;
            if !micros.is_finite() {
                return Err(LIMIT.into());
            }
            SqlInterval::new(months as i64, days as i64, micros.round() as i64)?
        }
        ("$divide", [Interval(v), Int(n)]) => {
            let mut total = Total::default();
            total.push(*v);
            return total.divide(*n);
        }
        ("$add" | "$subtract", [Interval(x), Interval(y)]) => {
            let mut total = Total::default();
            total.push(*x);
            total.push(if name == "$add" { *y } else { y.scale(-1)? });
            return total.divide(1);
        }
        ("$add", [Date(d), Int(n)] | [Int(n), Date(d)]) => return d.add(*n, 3).map(Date),
        ("$subtract", [Date(d), Int(n)]) => {
            return d.add(n.checked_neg().ok_or(RANGE)?, 3).map(Date);
        }
        ("$add", [v, Interval(step)] | [Interval(step), v]) => return shift(v, *step),
        ("$subtract", [v, Interval(step)]) => return shift(v, step.scale(-1)?),
        ("$subtract", [Date(x), Date(y)]) => SqlInterval::new(0, x.diff(*y, 3)?, 0)?,
        ("$subtract", [Time(x), Time(y)]) => SqlInterval::new(0, 0, x.0 - y.0)?,
        ("$subtract", [x, y]) => {
            let d = civil(x, Zone::Fixed(0))?.0 - civil(y, Zone::Fixed(0))?.0;
            SqlInterval::new(0, d / DAY, d % DAY)?
        }
        ("date_bucket" | "datetime_bucket" | "timestamp_bucket", [v, Interval(w), rest @ ..]) => {
            return bucket(v, *w, rest.first());
        }
        (_, [Interval(v)]) => v.justify(name)?,
        _ => return Err("invalid interval arguments".into()),
    };
    Ok(Interval(result))
}

#[test]
fn interval_literals_operators_and_casts() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT INTERVAL '1-2 3 4:5:6.77' YEAR TO SECOND,EXTRACT(MONTH FROM INTERVAL 14 MONTH), CAST(INTERVAL -2 HOUR AS STRING),INTERVAL 1 MONTH / 2,MAKE_INTERVAL(1,2,3,4,5,6),INTERVAL 1 DAY=INTERVAL 24 HOUR")?;
    assert_eq!(
        r.rows,
        [vec![
            Interval("1-2 3 4:5:6.770".parse()?),
            Int(2),
            Text("0-0 0 -2:0:0".into()),
            Interval(SqlInterval::new(0, 15, 0)?),
            Interval("1-2 3 4:5:6".parse()?),
            Bool(true)
        ]]
    );
    Ok(())
}
#[test]
fn month_buckets_compare_unclamped_origin_day_and_time() -> ResultOf<()> {
    let mut db = Database::new(vec![Table {
        name: "month_inputs".into(),
        columns: vec![("t".into(), Type::DateTime)],
        rows: vec![
            vec![DateTime("2024-02-29 09:59:59.999999".parse()?)],
            vec![DateTime("2024-02-29 10:00:00".parse()?)],
        ],
    }])?;
    let r = db.query(
        "SELECT DATE_BUCKET(DATE(t), INTERVAL 1 MONTH, DATE '2024-01-30'),
           DATE_BUCKET(DATE(t), INTERVAL 1 MONTH, DATE '2024-03-30'),
           DATETIME_BUCKET(t, INTERVAL 1 MONTH, DATETIME '2024-01-31 10:00:00')
         FROM month_inputs ORDER BY t",
    )?;
    let jan = Date("2024-01-30".parse()?);
    assert_eq!(
        r.rows,
        [
            vec![
                jan.clone(),
                jan.clone(),
                DateTime("2024-01-31 10:00:00".parse()?),
            ],
            vec![
                jan.clone(),
                jan,
                DateTime("2024-02-29 10:00:00".parse()?),
            ],
        ]
    );
    Ok(())
}

#[test]
fn month_bucket_emits_origin_day_and_floors_negative_offsets() -> ResultOf<()> {
    for (date, origin, width, expected) in [
        ("2023-03-28", "2023-02-28", 1, "2023-03-28"),
        ("2023-03-30", "2023-02-28", 1, "2023-03-28"),
        ("2023-03-31", "2023-02-28", 1, "2023-03-28"),
        ("2024-02-29", "2024-05-30", 3, "2023-11-30"),
        ("2024-03-28", "2024-05-30", 3, "2024-02-29"),
        ("9999-12-31", "9999-11-30", 1, "9999-12-30"),
    ] {
        assert_eq!(
            bucket(
                &Date(date.parse()?),
                SqlInterval::new(width, 0, 0)?,
                Some(&Date(origin.parse()?)),
            )?,
            Date(expected.parse()?),
            "{date}, {origin}, {width}"
        );
    }
    Ok(())
}

#[test]
fn temporal_bucket_width_rejects_mixed_day_and_clock_fields() -> ResultOf<()> {
    for value in [
        DateTime("2024-06-02 01:23:45.123456".parse()?),
        Timestamp("2024-06-02 01:23:45.123456+00".parse()?),
    ] {
        for (days, micros) in [(1, SECOND), (1, -SECOND), (-1, 2 * DAY)] {
            let result = bucket(&value, SqlInterval::new(0, days, micros)?, None);
            assert_eq!(result.unwrap_err(), "invalid bucket width");
        }
        for (days, micros) in [(1, 0), (0, DAY)] {
            let result = bucket(&value, SqlInterval::new(0, days, micros)?, None)?;
            assert_eq!(civil(&result, Zone::Fixed(0))?.time(), TimeOfDay(0));
        }
    }
    Ok(())
}

#[test]
fn civil_interval_shift_checks_day_boundary_before_clock_correction() -> ResultOf<()> {
    let upper = SqlInterval::new(0, 1, -HOUR)?;
    for value in [
        Date("9999-12-31".parse()?),
        DateTime("9999-12-31 00:00:00".parse()?),
    ] {
        assert!(shift(&value, upper).is_err());
    }
    let lower = SqlInterval::new(0, -1, HOUR)?;
    let value = DateTime("0001-01-01 23:30:00".parse()?);
    assert!(shift(&value, lower).is_err());
    let value = DateTime("9999-12-30 00:00:00".parse()?);
    assert_eq!(
        shift(&value, upper)?,
        DateTime("9999-12-30 23:00:00".parse()?)
    );
    Ok(())
}

#[test]
fn interval_bucket_and_shift() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT DATE_BUCKET(DATE '1949-12-31',INTERVAL 2 DAY),DATETIME_BUCKET(DATETIME '2022-02-03 01:26:35',INTERVAL 15 MINUTE),TIMESTAMP_BUCKET(TIMESTAMP '1969-12-31 23:59:30+00',INTERVAL 1 MINUTE),DATE '2024-01-31'+INTERVAL 1 MONTH, DATE '2024-01-31'-DATE '2024-01-29'")?;
    assert_eq!(
        r.rows,
        [vec![
            Date("1949-12-30".parse()?),
            DateTime("2022-02-03 01:15:00".parse()?),
            Timestamp(SqlTimestamp::new(-60 * SECOND)?),
            DateTime("2024-02-29 00:00:00".parse()?),
            Interval(SqlInterval::new(0, 2, 0)?)
        ]]
    );
    Ok(())
}
#[test]
fn interval_catalog_and_aggregates() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TABLE periods(x INTERVAL);INSERT periods VALUES (INTERVAL 3 MONTH),(INTERVAL 4 MONTH),(NULL);SELECT SUM(x),AVG(x),JUSTIFY_DAYS(INTERVAL 61 DAY),JUSTIFY_HOURS(INTERVAL 26 HOUR) FROM periods;")?;
    assert_eq!(
        r.rows,
        [vec![
            Interval(SqlInterval::new(7, 0, 0)?),
            Interval(SqlInterval::new(3, 15, 0)?),
            Interval(SqlInterval::new(2, 1, 0)?),
            Interval(SqlInterval::new(0, 1, 2 * HOUR)?)
        ]]
    );
    Ok(())
}
#[test]
fn interval_window_and_array_totals() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT SUM(INTERVAL n DAY) OVER(ORDER BY n ROWS BETWEEN 1 PRECEDING AND CURRENT ROW),ARRAY_AVG([INTERVAL n DAY,INTERVAL 1 DAY]) FROM UNNEST([1,2,3]) n ORDER BY n")?;
    assert_eq!(
        r.rows,
        [
            vec![
                Interval(SqlInterval::new(0, 1, 0)?),
                Interval(SqlInterval::new(0, 1, 0)?)
            ],
            vec![
                Interval(SqlInterval::new(0, 3, 0)?),
                Interval(SqlInterval::new(0, 1, DAY / 2)?)
            ],
            vec![
                Interval(SqlInterval::new(0, 5, 0)?),
                Interval(SqlInterval::new(0, 2, 0)?)
            ]
        ]
    );
    Ok(())
}
