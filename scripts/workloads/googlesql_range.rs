//! Half-open temporal ranges. NULL endpoints represent infinities.
use super::*;
use std::cmp::Ordering;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlRange {
    start: Value,
    end: Value,
}
fn compare_end(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Null, Null) => Ordering::Equal,
        (Null, _) => Ordering::Greater,
        (_, Null) => Ordering::Less,
        _ => a.cmp(b),
    }
}
impl Ord for SqlRange {
    fn cmp(&self, b: &Self) -> Ordering {
        self.start
            .cmp(&b.start)
            .then_with(|| compare_end(&self.end, &b.end))
    }
}
impl PartialOrd for SqlRange {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}
impl SqlRange {
    pub fn new(start: Value, end: Value) -> ResultOf<Self> {
        if !matches!(
            (&start, &end),
            (Date(_) | Null, Date(_) | Null)
                | (Timestamp(_) | Null, Timestamp(_) | Null)
                | (DateTime(_) | Null, DateTime(_) | Null)
        ) {
            return Err("incompatible range endpoints".into());
        }
        if start != Null && end != Null && start >= end {
            return Err("range start must precede end".into());
        }
        Ok(Self { start, end })
    }
    pub fn start(&self) -> &Value {
        &self.start
    }
    pub fn end(&self) -> &Value {
        &self.end
    }
    pub fn parse(text: &str, ty: Type) -> ResultOf<Self> {
        let (a, b) = text
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(')'))
            .and_then(|s| s.split_once(','))
            .ok_or("invalid range literal")?;
        let parse = |s: &str| -> ResultOf<Value> {
            let s = s.trim();
            if s.eq_ignore_ascii_case("UNBOUNDED") || s.eq_ignore_ascii_case("NULL") {
                return Ok(Null);
            }
            match ty {
                Type::Date => s.parse().map(Date),
                Type::DateTime => s.parse().map(DateTime),
                Type::Timestamp => s.parse().map(Timestamp),
                _ => Err("invalid range type".into()),
            }
        };
        Self::new(parse(a)?, parse(b)?)
    }
    fn contains(&self, v: &Value) -> bool {
        match v {
            Range(other) => self.start <= other.start && compare_end(&self.end, &other.end).is_ge(),
            _ => self.start <= *v && (self.end == Null || *v < self.end),
        }
    }
    fn overlaps(&self, b: &Self) -> bool {
        (self.end == Null || b.start < self.end) && (b.end == Null || self.start < b.end)
    }
}
impl fmt::Display for SqlRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let field = |v: &Value| match v {
            Date(d) => d.to_string(),
            DateTime(d) => d.to_string(),
            Timestamp(d) => d.to_string(),
            _ => "UNBOUNDED".into(),
        };
        write!(f, "[{}, {})", field(&self.start), field(&self.end))
    }
}
pub(super) fn supported(name: &str) -> bool {
    matches!(
        name,
        "range"
            | "range_start"
            | "range_end"
            | "range_is_start_unbounded"
            | "range_is_end_unbounded"
            | "range_overlaps"
            | "range_intersect"
            | "range_contains"
            | "generate_range_array"
    )
}
pub(super) fn eval(name: &str, args: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    Ok(match (name, args) {
        ("range", [a, b]) => Range(Box::new(SqlRange::new(a.clone(), b.clone())?)),
        (_, a) if a.contains(&Null) => Null,
        ("range_start", [Range(r)]) => r.start.clone(),
        ("range_end", [Range(r)]) => r.end.clone(),
        ("range_is_start_unbounded", [Range(r)]) => Bool(r.start == Null),
        ("range_is_end_unbounded", [Range(r)]) => Bool(r.end == Null),
        ("range_contains", [Range(r), v]) => Bool(r.contains(v)),
        ("range_overlaps", [Range(a), Range(b)]) => Bool(a.overlaps(b)),
        ("range_intersect", [Range(a), Range(b)]) => {
            if !a.overlaps(b) {
                return Err("ranges do not overlap".into());
            }
            let lo = std::cmp::max(&a.start, &b.start);
            let hi = if compare_end(&a.end, &b.end).is_lt() {
                &a.end
            } else {
                &b.end
            };
            Range(Box::new(SqlRange::new(lo.clone(), hi.clone())?))
        }
        ("generate_range_array", [Range(r), Interval(step), rest @ ..]) => {
            let (m, d, u) = step.parts();
            if [m, d, u].iter().filter(|x| **x != 0).count() != 1
                || m < 0
                || d < 0
                || u < 0
                || matches!(r.start, Date(_)) && u != 0
                || matches!(r.start, Timestamp(_)) && m != 0
            {
                return Err("invalid range array step".into());
            }
            if r.start == Null || r.end == Null {
                return Err("range array requires finite endpoints".into());
            }
            let partial = !matches!(rest, [Bool(false)]);
            let mut out = vec![];
            let mut start = r.start.clone();
            while start < r.end {
                if out.len() >= 1_000_000 {
                    return Err("range array size limit".into());
                }
                db.work(1)?;
                let next = match interval::shift(&start, *step) {
                    Ok(DateTime(dt)) if matches!(start, Date(_)) => Date(dt.date()),
                    Ok(v) => v,
                    Err(_) if partial => r.end.clone(),
                    Err(_) => break,
                };
                if next > r.end && !partial {
                    break;
                }
                let end = next.min(r.end.clone());
                let item = SqlRange::new(start, end.clone())?;
                db.bytes(std::mem::size_of::<SqlRange>() + std::mem::size_of::<Value>())?;
                out.push(Range(Box::new(item)));
                start = end;
            }
            Array(out)
        }
        _ => return Err("invalid range call".into()),
    })
}

#[test]
fn range_literal_unbounded_and_intersect() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH t AS (SELECT RANGE<DATE> '[UNBOUNDED, 2021-01-01)' a, RANGE(DATE '2020-01-01',NULL) b) SELECT RANGE_IS_START_UNBOUNDED(a), RANGE_IS_END_UNBOUNDED(b),RANGE_CONTAINS(a, DATE '2021-01-01'),RANGE_OVERLAPS(a,b),CAST(RANGE_INTERSECT(a,b) AS STRING),RANGE_CONTAINS(a,b) FROM t")?;
    assert_eq!(
        r.rows,
        [vec![
            Bool(true),
            Bool(true),
            Bool(false),
            Bool(true),
            Text("[2020-01-01, 2021-01-01)".into()),
            Bool(false)
        ]]
    );
    Ok(())
}
#[test]
fn range_array_and_catalog() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TABLE spans(r RANGE<DATE>); INSERT spans VALUES(RANGE<DATE> '[2020-01-01, 2020-03-15)');SELECT ARRAY_LENGTH(GENERATE_RANGE_ARRAY(r, INTERVAL 1 MONTH)),ARRAY_LENGTH(GENERATE_RANGE_ARRAY(r,INTERVAL 1 MONTH,FALSE)),RANGE_START(r),RANGE_END(r) FROM spans;")?;
    assert_eq!(
        r.rows,
        [vec![
            Int(3),
            Int(2),
            Date("2020-01-01".parse()?),
            Date("2020-03-15".parse()?)
        ]]
    );
    Ok(())
}
