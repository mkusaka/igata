//! Deterministic distributions over bounded input. Retain one entry
//! per distinct key, including the null group for TOP operations.
use super::*;

pub(super) fn supports(name: &str) -> bool {
    matches!(
        name,
        "approx_quantiles"
            | "approx_top_count"
            | "approx_top_sum"
            | "elementwise_sum"
            | "elementwise_avg"
    )
}
#[derive(Default)]
struct Total {
    count: i64,
    integer: i128,
    unsigned: bool,
    floating: Option<f64>,
    special: bool,
    decimal: Option<Box<decimal::Total>>,
    duration: Option<Box<temporal::IntervalTotal>>,
}
impl Total {
    fn push(&mut self, v: &Value) -> ResultOf<()> {
        match v {
            Null => return Ok(()),
            Int(n) => self.integer += i128::from(*n),
            Int32(n) => self.integer += i128::from(*n),
            Uint32(_) | Uint64(_) => {
                self.unsigned = true;
                self.integer += widths::integer(v).unwrap()
            }
            Double(f) | Float32(f) => {
                self.special |= !f.get().is_finite();
                *self.floating.get_or_insert(0.) += f.get();
            }
            Value::Numeric(_) => self.decimal.get_or_insert_with(Default::default).push(v)?,
            Interval(v) => self.duration.get_or_insert_with(Default::default).push(*v),
            _ => return Err("expected number or interval".into()),
        }
        self.count += 1;
        Ok(())
    }
    fn finish(&self, average: bool) -> ResultOf<Value> {
        let n = if average { self.count } else { 1 };
        if self.count == 0 {
            return Ok(Null);
        }
        if let Some(d) = &self.decimal {
            return d.finish(if average { "avg" } else { "sum" });
        }
        if let Some(d) = &self.duration {
            return d.divide(n);
        }
        if let Some(f) = self.floating {
            let mean = f / n as f64;
            return if self.special {
                Ok(values::ieee(mean))
            } else {
                number(mean)
            };
        }
        if average {
            return number(self.integer as f64 / n as f64);
        }
        if self.unsigned {
            return self
                .integer
                .try_into()
                .map(Uint64)
                .map_err(|_| "UINT64 overflow".into());
        }
        self.integer
            .try_into()
            .map(Int)
            .map_err(|_| "INT64 overflow".into())
    }
}
#[derive(Default)]
pub(super) struct State {
    groups: BTreeMap<Value, Total>,
    columns: Option<Vec<Total>>,
    size: Option<usize>,
    n: usize,
    max_payload: usize,
}
impl State {
    pub(super) fn push(
        &mut self,
        func: &Aggregate,
        key: Value,
        row: &Row,
        db: &Execution<'_>,
    ) -> ResultOf<()> {
        let name = func.name.as_str();
        if name.starts_with("elementwise_") {
            let Array(items) = key else {
                return Err("expected array".into());
            };
            db.work(items.len())?;
            if self.columns.is_none() {
                db.bytes(items.len().saturating_mul(std::mem::size_of::<Total>()))?;
            }
            let columns = self.columns.get_or_insert_with(|| {
                std::iter::repeat_with(Total::default)
                    .take(items.len())
                    .collect()
            });
            if columns.len() != items.len() {
                return Err("mismatched elementwise input length".into());
            }
            for (total, v) in columns.iter_mut().zip(&items) {
                total.push(v)?;
            }
            return Ok(());
        }
        if self.size.is_none() {
            let Int(n) = func
                .args
                .last()
                .ok_or("missing result size")?
                .eval(row, db)?
            else {
                return Err("invalid result size".into());
            };
            if !(1..=1_000_000).contains(&n) {
                return Err("distribution result size must be between 1 and 1000000".into());
            }
            if name == "approx_quantiles" {
                db.work(n as usize + 1)?;
                db.bytes((n as usize + 1) * std::mem::size_of::<Value>())?;
            }
            self.size = Some(n as usize);
        }
        let total = match self.groups.entry(key) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let before = db.bytes.get();
                db.payload(e.key())?;
                // A single large value may occupy every quantile.
                let payload = before - db.bytes.get();
                if name == "approx_quantiles" && payload > self.max_payload {
                    db.bytes((payload - self.max_payload).saturating_mul(self.size.unwrap() + 1))?;
                    self.max_payload = payload;
                }
                db.bytes(std::mem::size_of::<(Value, Total)>())?;
                e.insert(Total::default())
            }
        };
        if name == "approx_top_sum" {
            let weight = func.args.get(1).ok_or("missing weight")?.eval(row, db)?;
            if match &weight {
                Int(n) => *n < 0,
                Uint64(_) => false,
                Double(n) => n.get() < 0.0 || n.get().is_nan(),
                Value::Numeric(n) => *n < Numeric::parse("0", n.big())?,
                _ => false,
            } {
                return Err("APPROX_TOP_SUM expects a nonnegative weight".into());
            }
            total.push(&weight)?;
        } else {
            total.count += 1;
        }
        self.n += 1;
        Ok(())
    }
    pub(super) fn finish(&self, name: &str) -> ResultOf<Value> {
        if let Some(columns) = &self.columns {
            return columns
                .iter()
                .map(|c| c.finish(name == "elementwise_avg"))
                .collect::<ResultOf<_>>()
                .map(Array);
        }
        let Some(size) = self.size else {
            return Ok(Null);
        };
        if name == "approx_quantiles" {
            let mut result = Vec::with_capacity(size + 1);
            let mut end = 0;
            for (key, total) in &self.groups {
                end += total.count as usize;
                while result.len() <= size
                    && (result.len() as u64 * (self.n - 1) as u64 + (size / 2) as u64)
                        / (size as u64)
                        < end as u64
                {
                    result.push(key.clone())
                }
            }
            return Ok(Array(result));
        }
        let count = name == "approx_top_count";
        let mut ranked = self
            .groups
            .iter()
            .map(|(k, t)| {
                Ok((
                    if count {
                        Int(t.count)
                    } else {
                        t.finish(false)?
                    },
                    k,
                ))
            })
            .collect::<ResultOf<Vec<_>>>()?;
        let cmp =
            |(x, a): &(Value, &Value), (y, b): &(Value, &Value)| y.cmp(x).then_with(|| a.cmp(b));
        if ranked.len() > size {
            ranked.select_nth_unstable_by(size, cmp);
            ranked.truncate(size);
        }
        ranked.sort_unstable_by(cmp);
        Ok(Array(
            ranked
                .into_iter()
                .map(|(total, key)| {
                    Struct(vec![
                        ("value".into(), key.clone()),
                        (if count { "count" } else { "sum" }.into(), total),
                    ])
                })
                .collect(),
        ))
    }
}

#[test]
fn distribution_top_and_quantiles() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT APPROX_COUNT_DISTINCT(x), APPROX_QUANTILES(x,2), APPROX_QUANTILES(DISTINCT x,2 RESPECT NULLS),APPROX_TOP_COUNT(x,2)[OFFSET(0)].value,APPROX_TOP_SUM(x,COALESCE(x,0),1)[OFFSET(0)].sum FROM UNNEST([1,1,1,2,4,NULL]) x")?;
    assert_eq!(
        r.rows,
        [vec![
            Int(3),
            Array(vec![Int(1), Int(1), Int(4)]),
            Array(vec![Null, Int(2), Int(4)]),
            Int(1),
            Int(4)
        ]]
    );
    let r=db.query("SELECT APPROX_TOP_COUNT(x,1),APPROX_COUNT_DISTINCT(x),APPROX_QUANTILES(x,2) FROM UNNEST(ARRAY<INT64>[]) x")?;
    assert_eq!(r.rows, [vec![Null, Int(0), Null]]);
    assert!(
        db.query("SELECT APPROX_TOP_SUM(x,-1,1) FROM UNNEST([1]) x")
            .is_err()
    );
    Ok(())
}
#[test]
fn distribution_elementwise() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query(
        "SELECT ELEMENTWISE_SUM([x,2,NULL]),ELEMENTWISE_AVG([x,2,NULL]) FROM UNNEST([2,3]) x",
    )?;
    assert_eq!(
        r.rows,
        [vec![
            Array(vec![Int(5), Int(4), Null]),
            Array(vec![number(2.5)?, number(2.)?, Null])
        ]]
    );
    assert!(
        db.query("SELECT ELEMENTWISE_SUM(x) FROM (SELECT [1] x UNION ALL SELECT [1,2])")
            .is_err()
    );
    Ok(())
}
