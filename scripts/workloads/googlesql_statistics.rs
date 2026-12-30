//! Statistics for grouped and windowed expressions.
use super::*;

pub(super) fn real(v: &Value) -> ResultOf<f64> {
    match v {
        Int(v) => Ok(*v as f64),
        Double(v) => Ok(v.get()),
        _ => Err("expected numeric value".into()),
    }
}

// Welford updates avoid subtracting large raw sums of squares.
#[derive(Default)]
pub(super) struct Moments {
    x: f64,
    y: f64,
    xx: f64,
    yy: f64,
    xy: f64,
    decimal: Option<Box<decimal::DecimalMoments>>,
}
impl Moments {
    pub(super) fn push(&mut self, x: &Value, y: Option<&Value>, count: i64) -> ResultOf<()> {
        if let Value::Numeric(x) = x {
            let y = match y {
                Some(Value::Numeric(n)) => Some(n),
                None => None,
                _ => return Err("inconsistent decimal moment arguments".into()),
            };
            self.decimal.get_or_insert_with(Default::default).push(x, y);
            return Ok(());
        }
        let x = real(x)?;
        let y = y.map(real).transpose()?.unwrap_or(0.0);
        let dx = x - self.x;
        let dy = y - self.y;
        self.x += dx / count as f64;
        self.y += dy / count as f64;
        self.xx += dx * (x - self.x);
        self.yy += dy * (y - self.y);
        self.xy += dx * (y - self.y);
        Ok(())
    }
    pub(super) fn finish(&self, name: &str, count: i64) -> ResultOf<Value> {
        let sample = name.ends_with("_samp");
        if count < if sample || name == "corr" { 2 } else { 1 } {
            return Ok(Null);
        }
        if let Some(m) = &self.decimal {
            return Ok(ieee(m.finish(name, count)));
        }
        let n = (count - i64::from(sample)) as f64;
        Ok(ieee(match name {
            "corr" => self.xy / self.xx.sqrt() / self.yy.sqrt(),
            "var_pop" | "var_samp" => self.xx / n,
            "stddev_pop" | "stddev_samp" => (self.xx / n).sqrt(),
            _ => self.xy / n,
        }))
    }
}

pub(super) fn percentile(func: &Aggregate, rows: &[Row], db: &Execution<'_>) -> ResultOf<Value> {
    let Some(first) = rows.first() else {
        return Ok(Null);
    };
    let [expr, p] = func.args.as_slice() else {
        return Err("expected two percentile arguments".into());
    };
    let probability = p.eval(first, db)?;
    let p = match &probability {
        Value::Numeric(n) => {
            if n.rank(1).is_ok() {
                0.0
            } else {
                -1.0
            }
        }
        _ => real(&probability)?,
    };
    if !(0.0..=1.0).contains(&p) {
        return if func.safe {
            Ok(Null)
        } else {
            Err("invalid percentile".into())
        };
    }
    db.bytes(rows.len().saturating_mul(std::mem::size_of::<Value>()))?;
    let mut values = Vec::with_capacity(rows.len());
    for row in rows {
        let v = expr.eval(row, db)?;
        if v != Null || !func.ignore_nulls {
            db.payload(&v)?;
            values.push(v);
        }
    }
    let n = values.len();
    if n == 0 {
        return Ok(Null);
    }
    if let Value::Numeric(p) = probability {
        let discrete = func.name == "percentile_disc";
        let (i, f) = p.rank(if discrete { n } else { n - 1 })?;
        if discrete {
            let i = if f.zero() { i.saturating_sub(1) } else { i };
            return Ok(values.select_nth_unstable(i).1.clone());
        }
        let (_, a, rest) = values.select_nth_unstable(i);
        if f.zero() {
            return Ok(a.clone());
        }
        let b = rest.iter().min().ok_or("missing percentile neighbor")?;
        if a == &Null {
            return Ok(b.clone());
        }
        if let (Value::Numeric(a), Value::Numeric(b)) = (&*a, b) {
            return Ok(Value::Numeric(a.interpolate(b, &f)?));
        }
        return Err("expected decimal percentile inputs".into());
    }
    if func.name == "percentile_disc" {
        let i = ((p * n as f64).ceil() as usize).saturating_sub(1);
        return Ok(values.select_nth_unstable(i).1.clone());
    }
    let pos = p * (n - 1) as f64;
    let i = pos.floor() as usize;
    let frac = pos.fract();
    let (_, a, rest) = values.select_nth_unstable(i);
    if frac == 0.0 {
        return Ok(a.clone());
    }
    let b = rest.iter().min().ok_or("missing percentile neighbor")?;
    if a == &Null {
        return Ok(b.clone());
    }
    number(real(a)? * (1.0 - frac) + real(b)? * frac)
}

#[test]
fn statistics_depth_is_not_a_recursive_input() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let s = "WITH RECURSIVE r AS (SELECT 1 AS n UNION ALL SELECT n+1 FROM r) WITH DEPTH AS d BETWEEN @lo AND @hi SELECT n,d FROM r ORDER BY d";
    let range = |l, h| {
        [
            Parameter::named("lo", Type::Int64, Int(l)),
            Parameter::named("hi", Type::Int64, Int(h)),
        ]
    };
    assert_eq!(
        db.query_with(s, &range(1, 3))?.rows,
        [
            vec![Int(2), Int(1)],
            vec![Int(3), Int(2)],
            vec![Int(4), Int(3)]
        ]
    );
    assert_eq!(db.query_with(s, &range(0, 0))?.rows, [vec![Int(1), Int(0)]]);
    assert!(db.query_with(s, &range(4, 3)).is_err());
    assert_eq!(db.query("WITH RECURSIVE r AS (SELECT 1 n UNION ALL SELECT n+1 FROM r WHERE n<3) WITH DEPTH AS d SELECT d FROM r ORDER BY d")?.rows,[vec![Int(0)],vec![Int(1)],vec![Int(2)]]);
    Ok(())
}
#[test]
fn statistics_having_ties_and_nulls() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH t AS (SELECT 1 x,1 k UNION ALL SELECT 2,2 UNION ALL SELECT 3,2 UNION ALL SELECT 4,NULL) SELECT ANY_VALUE(x HAVING MIN k),SUM(x HAVING MAX k), ARRAY_AGG(x HAVING MAX k ORDER BY x DESC LIMIT 1), ARRAY_CONCAT_AGG([x,k] ORDER BY x LIMIT 2) FROM t")?;
    assert_eq!(
        r.rows,
        [vec![
            Int(1),
            Int(5),
            Array(vec![Int(3)]),
            Array(vec![Int(1), Int(1), Int(2), Int(2)])
        ]]
    );
    assert_eq!(
        db.query("SELECT ANY_VALUE(x HAVING MAX CAST(NULL AS INT64)) FROM UNNEST([0,1]) x")?
            .rows,
        [vec![Null]]
    );
    Ok(())
}
#[test]
fn statistics_moments_and_window() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let row=db.query("SELECT VAR_POP(x), VARIANCE(x), STDDEV(x), STDDEV_POP(x), CORR(x,y), COVAR_POP(x,y), COVAR_SAMP(x,y) FROM (SELECT 1 x,5 y UNION ALL SELECT 2,3 UNION ALL SELECT 3,1 UNION ALL SELECT NULL,10)")?.rows.remove(0);
    for (v, x) in row
        .iter()
        .zip([2.0 / 3.0, 1., 1., (2.0f64 / 3.).sqrt(), -1., -4. / 3., -2.])
    {
        assert!((real(v)? - x).abs() < 1e-12)
    }
    assert_eq!(db.query("SELECT VAR_SAMP(x) OVER(ORDER BY x ROWS UNBOUNDED PRECEDING) FROM UNNEST([1,2,3]) x ORDER BY x")?.rows,[vec![Null],vec![number(0.5)?],vec![number(1.0)?]]);
    Ok(())
}
#[test]
fn statistics_percentile_partition() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let result=db.query("SELECT PERCENTILE_CONT(x,0.5) OVER(), PERCENTILE_DISC(x,0.5) OVER(), PERCENTILE_CONT(x,0.25 RESPECT NULLS) OVER(), PERCENTILE_DISC(x,0 RESPECT NULLS) OVER() FROM UNNEST([NULL,1,3,5,8]) x LIMIT 1")?;
    assert_eq!(result.rows, [vec![number(4.)?, Int(3), number(1.)?, Null]]);
    assert_eq!(db.query("SELECT PERCENTILE_DISC(x,0.5) OVER (PARTITION BY k) FROM (SELECT 1 k, 'a' x UNION ALL SELECT 1, 'b' UNION ALL SELECT 2,'z') ORDER BY k")?.rows,[vec![Text("a".into())],vec![Text("a".into())],vec![Text("z".into())]]);
    Ok(())
}

#[test]
fn decimal_statistics_keep_small_differences() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT VAR_POP(x), COVAR_POP(x,x),CORR(x,x) FROM UNNEST([NUMERIC '99999999999999999999999999991',NUMERIC '99999999999999999999999999993']) x")?;
    assert_eq!(r.rows, [vec![ieee(1.), ieee(1.), ieee(1.)]]);
    let r=db.query("SELECT PERCENTILE_CONT(x,BIGNUMERIC '0.5') OVER (),PERCENTILE_DISC(x,BIGNUMERIC '0.50000000000000000000000000000000000001') OVER () FROM UNNEST([BIGNUMERIC '2',BIGNUMERIC '4']) x LIMIT 1")?;
    assert_eq!(
        r.rows,
        [vec![
            Value::Numeric(Numeric::parse("3", true)?),
            Value::Numeric(Numeric::parse("4", true)?)
        ]]
    );
    Ok(())
}
