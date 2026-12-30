//! Native array functions, including guest-resolved inline lambdas.
use super::*;
#[path = "googlesql_maps.rs"]
mod maps;
#[path = "googlesql_vectors.rs"]
mod vectors;
pub(super) use maps::make_map;

pub(super) fn supports(name: &str) -> bool {
    maps::supports(name)
        || vectors::supports(name)
        || matches!(
            name,
            "apply"
                | "flatten"
                | "array_first"
                | "array_first_n"
                | "array_last_n"
                | "array_remove_first_n"
                | "array_remove_last_n"
                | "array_last"
                | "array_min"
                | "array_max"
                | "array_avg"
                | "array_sum"
                | "array_slice"
                | "array_distinct"
                | "array_is_distinct"
                | "array_filter"
                | "array_reduce"
                | "array_transform"
                | "array_includes"
                | "array_includes_any"
                | "array_includes_all"
                | "array_find"
                | "array_offset"
                | "array_find_all"
                | "array_offsets"
                | "array_zip"
        )
}

pub(super) struct Call {
    pub(super) name: String,
    pub(super) args: Vec<Expr>,
    pub(super) aliases: Vec<String>,
    pub(super) lambda: Option<(Vec<Column>, Expr)>,
    pub(super) finisher: Option<(Vec<Column>, Expr)>,
    pub(super) safe: bool,
}

impl Call {
    pub(super) fn eval(&self, row: &Row, tables: &Execution<'_>) -> ResultOf<Value> {
        let args = self
            .args
            .iter()
            .map(|e| e.eval(row, tables))
            .collect::<ResultOf<Vec<_>>>()?;
        if maps::supports(&self.name) {
            return self.map(&args, row, tables);
        }
        if self.name == "array_reduce" {
            return self.reduce(&args, row, tables);
        }
        if self.name == "apply" || self.name == "nullif" {
            let Some((ids, body)) = &self.lambda else {
                return Err("missing APPLY lambda".into());
            };
            let ([id], [value]) = (ids.as_slice(), args.as_slice()) else {
                return Err("wrong APPLY arity".into());
            };
            let mut scope = row.clone();
            scope.insert(*id, value.clone());
            let result = body.eval(&scope, tables)?;
            return Ok(if self.name == "nullif" {
                if result == Bool(true) {
                    Null
                } else {
                    value.clone()
                }
            } else {
                result
            });
        }
        if args.contains(&Null) {
            return Ok(Null);
        }
        let result = if vectors::supports(&self.name) {
            vectors::eval(&self.name, &args, tables)
        } else {
            self.apply(&args, row, tables)
        };
        match result {
            Err(message)
                if self.safe
                    && matches!(
                        message.as_str(),
                        "empty array"
                            | "INT64 arithmetic error"
                            | "STRICT requires equal array lengths"
                            | "negative array length"
                            | "interval out of range"
                            | "decimal out of range"
                            | "non-finite DOUBLE"
                            | "zero cosine vector"
                            | "invalid vector element"
                            | "invalid vector encoding"
                            | "duplicate sparse dimension"
                            | "vector length mismatch"
                    ) =>
            {
                Ok(Null)
            }
            other => other,
        }
    }
    fn reduce(&self, args: &[Value], row: &Row, tables: &Execution<'_>) -> ResultOf<Value> {
        let [input, initial @ .., ignore] = args else {
            return Err("missing ARRAY_REDUCE options".into());
        };
        if input == &Null || ignore == &Null {
            return Ok(Null);
        }
        let (Array(items), Bool(ignore)) = (input, ignore) else {
            return Err("invalid ARRAY_REDUCE options".into());
        };
        let (ids, body) = self.lambda.as_ref().ok_or("missing reducer")?;
        let [acc, current, index @ ..] = ids.as_slice() else {
            return Err("wrong reducer arity".into());
        };
        tables.work(items.len())?;
        let mut scope = row.clone();
        let mut state = initial.first().cloned();
        for (i, v) in items.iter().enumerate() {
            if *ignore && v == &Null {
                continue;
            }
            if let Some(prev) = state.take() {
                scope.insert(*acc, prev);
                scope.insert(*current, v.clone());
                if let [id] = index {
                    scope.insert(*id, Int(i as i64))
                }
                state = Some(body.eval(&scope, tables)?);
            } else {
                state = Some(v.clone())
            }
        }
        let Some(result) = state else { return Ok(Null) };
        if let Some((ids, finish)) = &self.finisher {
            let [id] = ids.as_slice() else {
                return Err("wrong finisher arity".into());
            };
            scope.insert(*id, result);
            return finish.eval(&scope, tables);
        }
        Ok(result)
    }
    fn apply(&self, args: &[Value], row: &Row, tables: &Execution<'_>) -> ResultOf<Value> {
        let name = self.name.as_str();
        let Some(Array(items)) = args.first() else {
            return Err("expected array argument".into());
        };
        if name == "flatten" {
            let depth = match &args[1..] {
                [] => 1,
                [Int(n)] if *n >= 0 => *n,
                _ => return Err("invalid FLATTEN depth".into()),
            };
            let mut out = vec![];
            let mut pending = items.iter().rev().map(|x| (x, depth)).collect::<Vec<_>>();
            while let Some((v, d)) = pending.pop() {
                tables.work(1)?;
                if let Array(a) = v
                    && d > 0
                {
                    pending.extend(a.iter().rev().map(|x| (x, d - 1)));
                } else {
                    tables.payload(v)?;
                    out.push(v.clone());
                }
            }
            return Ok(Array(out));
        }
        let mut scope = row.clone();
        let mut invoke = |values: &[&Value]| -> ResultOf<Value> {
            let (ids, body) = self.lambda.as_ref().ok_or("missing lambda")?;
            if ids.len() > values.len() {
                return Err("wrong lambda arity".into());
            }
            for (id, v) in ids.iter().zip(values) {
                scope.insert(*id, (**v).clone());
            }
            body.eval(&scope, tables)
        };
        if name == "array_zip" {
            let (mode, rest) = args.split_last().ok_or("missing ZIP mode")?;
            let lists = rest
                .iter()
                .map(|v| match v {
                    Array(xs) => Ok(xs),
                    _ => Err("expected ARRAY"),
                })
                .collect::<Result<Vec<_>, _>>()?;
            let lengths = lists.iter().map(|xs| xs.len());
            let n = match mode {
                Enum { number: 1, .. } => lengths.max().unwrap_or(0),
                Enum { number: 2, .. } => lengths.min().unwrap_or(0),
                Enum { number: 3, .. } if lengths.into_iter().all(|n| n == items.len()) => {
                    items.len()
                }
                Enum { number: 3, .. } => return Err("STRICT requires equal array lengths".into()),
                _ => return Err("invalid ARRAY_ZIP mode".into()),
            };
            tables.work(n.saturating_mul(lists.len()))?;
            let mut output = vec![];
            let mut cells = Vec::with_capacity(lists.len());
            for i in 0..n {
                cells.clear();
                cells.extend(lists.iter().map(|a| a.get(i).unwrap_or(&Null)));
                output.push(if self.lambda.is_some() {
                    invoke(&cells)?
                } else {
                    Struct(
                        cells
                            .iter()
                            .enumerate()
                            .map(|(j, v)| {
                                (
                                    self.aliases.get(j).cloned().unwrap_or_default(),
                                    (**v).clone(),
                                )
                            })
                            .collect(),
                    )
                });
            }
            return Ok(Array(output));
        }
        tables.work(items.len())?;
        let values = items.iter().filter(|v| **v != Null);
        Ok(match (name, args) {
            (
                "array_first_n" | "array_last_n" | "array_remove_first_n" | "array_remove_last_n",
                [_, Int(n)],
            ) => {
                if *n < 0 {
                    return Err("negative array length".into());
                }
                let n = usize::try_from(*n).unwrap_or(usize::MAX).min(items.len());
                Array(
                    match name {
                        "array_first_n" => &items[..n],
                        "array_last_n" => &items[items.len() - n..],
                        "array_remove_first_n" => &items[n..],
                        _ => &items[..items.len() - n],
                    }
                    .to_vec(),
                )
            }
            ("array_first", _) => items.first().ok_or("empty array")?.clone(),
            ("array_last", _) => items.last().ok_or("empty array")?.clone(),
            ("array_min" | "array_max", _) => items
                .iter()
                .find(|v| values::nan(v))
                .or_else(|| {
                    if name == "array_min" {
                        values.min()
                    } else {
                        values.max()
                    }
                })
                .cloned()
                .unwrap_or(Null),
            ("array_sum" | "array_avg", _)
                if matches!(values.clone().next(), Some(Interval(_))) =>
            {
                let mut total = temporal::IntervalTotal::default();
                let mut n = 0;
                for v in values {
                    let Interval(i) = v else {
                        return Err("expected interval array".into());
                    };
                    total.push(*i);
                    n += 1;
                }
                total.divide(if name == "array_sum" { 1 } else { n })?
            }
            ("array_sum" | "array_avg", _)
                if matches!(values.clone().next(), Some(Value::Numeric(_))) =>
            {
                decimal::aggregate(&name[6..], &values.cloned().collect::<Vec<_>>())?
            }
            ("array_sum" | "array_avg", _) => {
                let mut n = 0;
                let mut total = 0i128;
                let mut sum = None;
                let mut unsigned = false;
                for v in values {
                    n += 1;
                    match v {
                        Int(i) => total += i128::from(*i),
                        Int32(i) => total += i128::from(*i),
                        Uint32(_) | Uint64(_) => {
                            unsigned = true;
                            total += widths::integer(v).unwrap()
                        }
                        Double(f) | Float32(f) => *sum.get_or_insert(0.0) += f.get(),
                        _ => return Err("unsupported array reduction".into()),
                    }
                }
                if n == 0 {
                    Null
                } else if name == "array_avg" {
                    values::arithmetic(sum.unwrap_or(total as f64) / f64::from(n), items)?
                } else if let Some(f) = sum {
                    values::arithmetic(f, items)?
                } else if unsigned {
                    Uint64(total.try_into().map_err(|_| "UINT64 arithmetic error")?)
                } else {
                    Int(total.try_into().map_err(|_| "INT64 arithmetic error")?)
                }
            }
            ("array_slice", [_, Int(lo), Int(hi)]) => {
                let n = items.len() as i64;
                let offset = |v: i64| if v < 0 { n + v } else { v };
                let start = offset(*lo).clamp(0, n) as usize;
                let end = offset(*hi).min(n - 1).max(-1) + 1;
                Array(items.get(start..end as usize).unwrap_or_default().to_vec())
            }
            ("array_distinct" | "array_is_distinct", _) => {
                let mut seen = BTreeSet::new();
                if name == "array_is_distinct" {
                    Bool(items.iter().all(|v| seen.insert(v)))
                } else {
                    Array(items.iter().filter(|v| seen.insert(*v)).cloned().collect())
                }
            }
            ("array_includes_all" | "array_includes_any", [_, Array(needles)]) => {
                tables.work(items.len().saturating_mul(needles.len()))?;
                let found = |v: &Value| items.iter().any(|x| equal(v, x) == Bool(true));
                Bool(if name == "array_includes_all" {
                    needles.iter().all(found)
                } else {
                    needles.iter().any(found)
                })
            }
            _ => {
                let single = matches!(name, "array_find" | "array_offset");
                let last = matches!(args.last(),Some(Enum{name,..}) if name=="LAST");
                let mut output = vec![];
                for (i, v) in items.iter().enumerate() {
                    let index = Int(i as i64);
                    let result = if self.lambda.is_some() {
                        invoke(&[v, &index])?
                    } else {
                        equal(v, args.get(1).ok_or("missing search value")?)
                    };
                    if name == "array_transform" {
                        output.push(result);
                        continue;
                    }
                    if result != Bool(true) {
                        continue;
                    }
                    if name == "array_includes" {
                        return Ok(Bool(true));
                    }
                    let value = if matches!(name, "array_offset" | "array_offsets") {
                        index
                    } else {
                        v.clone()
                    };
                    if single {
                        if !last {
                            return Ok(value);
                        }
                        output.clear();
                    }
                    output.push(value);
                }
                if single {
                    output.pop().unwrap_or(Null)
                } else if name == "array_includes" {
                    Bool(false)
                } else {
                    Array(output)
                }
            }
        })
    }
}
#[test]
fn collection_reductions_and_distinct() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH t AS(SELECT [NULL,4,2,4] a) SELECT ARRAY_MAX(a),ARRAY_MIN(a),ARRAY_SUM(a),ARRAY_AVG(a),ARRAY_DISTINCT(a),ARRAY_IS_DISTINCT(a),ARRAY_SLICE(a,-3,-2),ARRAY_LAST(a),SAFE.ARRAY_FIRST(ARRAY<INT64>[]) FROM t")?;
    assert_eq!(
        r.rows,
        [vec![
            Int(4),
            Int(2),
            Int(10),
            number(10.0 / 3.0)?,
            Array(vec![Null, Int(4), Int(2)]),
            Bool(false),
            Array(vec![Int(4), Int(2)]),
            Int(4),
            Null
        ]]
    );
    assert_eq!(
        db.query("SELECT [1,NULL]=[1,NULL],[2]<[3],[4,5][1]")?.rows,
        [vec![Null, Bool(true), Int(5)]]
    );
    Ok(())
}
#[test]
fn collection_lambdas_and_search() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH t AS(SELECT [3,1,3] a,2 k) SELECT ARRAY_TRANSFORM(ARRAY_FILTER(a,x->x>k),(v,i)->v+i),ARRAY_FIND(a,x->x<2),ARRAY_OFFSET(a,3,'LAST'),ARRAY_OFFSETS(a,3),ARRAY_INCLUDES(a,x->x>5),ARRAY_INCLUDES_ANY(a,[1,2]),ARRAY_INCLUDES_ALL(a,[1,2]) FROM t")?;
    assert_eq!(
        r.rows,
        [vec![
            Array(vec![Int(3), Int(4)]),
            Int(1),
            Int(2),
            Array(vec![Int(0), Int(2)]),
            Bool(false),
            Bool(true),
            Bool(false)
        ]]
    );
    Ok(())
}
#[test]
fn collection_zip_modes() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ARRAY_ZIP([1,2],[3],(x,y)->x+y,mode=>'PAD'), ARRAY_ZIP([1,2] AS a,[3] AS b,mode=>'TRUNCATE')")?;
    assert_eq!(
        r.rows,
        [vec![
            Array(vec![Int(4), Null]),
            Array(vec![Struct(vec![
                ("a".into(), Int(1)),
                ("b".into(), Int(3))
            ])])
        ]]
    );
    assert!(
        db.query("SELECT ARRAY_ZIP([1,2],[3],mode=>'STRICT')")
            .is_err()
    );
    Ok(())
}

#[test]
fn collection_special_doubles() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH t AS (SELECT [1.0,CAST('NaN' AS DOUBLE),NULL] a) SELECT ARRAY_MIN(a),ARRAY_MAX(a),ARRAY_SUM(a),ARRAY_AVG(a) FROM t")?;
    assert!(r.rows[0].iter().all(values::nan));
    let r = db.query(
        "SELECT ARRAY_SUM([1.0,CAST('+inf' AS DOUBLE)]),ARRAY_AVG([CAST('-inf' AS DOUBLE),2.0])",
    )?;
    assert_eq!(
        r.rows,
        [vec![
            values::ieee(f64::INFINITY),
            values::ieee(f64::NEG_INFINITY)
        ]]
    );
    assert!(db.query("SELECT ARRAY_SUM([1e308,1e308])").is_err());
    Ok(())
}

#[test]
fn array_extrema_preserve_float_width_with_nan() -> ResultOf<()> {
    let float = widths::float;
    let double = values::ieee;
    let mut db = Database::new(vec![Table {
        name: "extrema_inputs".into(),
        columns: vec![
            ("id".into(), Type::Int64),
            ("f".into(), Type::Array(&Type::Float32)),
            ("d".into(), Type::Array(&Type::Double)),
        ],
        rows: vec![
            vec![
                Int(1),
                Array(vec![float(1.0), float(f32::NAN), Null, float(-2.0)]),
                Array(vec![double(1.0), double(f64::NAN), Null, double(-2.0)]),
            ],
            vec![
                Int(2),
                Array(vec![float(1.0), Null, float(-2.0)]),
                Array(vec![double(1.0), Null, double(-2.0)]),
            ],
            vec![Int(3), Array(vec![Null]), Array(vec![Null])],
        ],
    }])?;
    let r = db.query(
        "SELECT ARRAY_MIN(f), ARRAY_MAX(f), ARRAY_MIN(d), ARRAY_MAX(d)
         FROM extrema_inputs ORDER BY id",
    )?;
    assert_eq!(
        r.rows,
        [
            vec![
                float(f32::NAN),
                float(f32::NAN),
                double(f64::NAN),
                double(f64::NAN),
            ],
            vec![float(-2.0), float(1.0), double(-2.0), double(1.0)],
            vec![Null; 4],
        ]
    );
    Ok(())
}

#[test]
fn collection_prefix_suffix() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ARRAY_FIRST_N([1,2],3),ARRAY_LAST_N([1,2],1),ARRAY_REMOVE_FIRST_N([1,2],1),ARRAY_REMOVE_LAST_N([1,2],0),SAFE.ARRAY_FIRST_N([1],-1)")?;
    assert_eq!(
        r.rows,
        [vec![
            Array(vec![Int(1), Int(2)]),
            Array(vec![Int(2)]),
            Array(vec![Int(2)]),
            Array(vec![Int(1), Int(2)]),
            Null
        ]]
    );
    Ok(())
}
#[test]
fn collection_chained_calls() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ('ab').UPPER().REVERSE(), ([1,2,3]).ARRAY_LAST_N(2).ARRAY_SUM(), SAFE.ARRAY_TRANSFORM([1,2],x->x*2)")?;
    assert_eq!(
        r.rows,
        [vec![Text("BA".into()), Int(5), Array(vec![Int(2), Int(4)])]]
    );
    Ok(())
}

#[test]
fn guest_scalar_apply() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query("SELECT APPLY(3, x -> x*x), APPLY(CAST(NULL AS INT64), x -> IFNULL(x,5))")?;
    assert_eq!(r.rows, [vec![Int(9), Int(5)]]);
    Ok(())
}

// Preserve integer and decimal widths. A step that overflows the value
// domain after the final in-range element terminates the series.
pub(super) fn generate(args: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    const LIMIT: usize = 1_000_000;
    let limit = "GENERATE_ARRAY exceeds the element limit";
    let mut out = vec![];
    match args {
        [Uint64(start), Uint64(end), rest @ ..] => {
            let step = match rest {
                [] => 1,
                [Uint64(n)] if *n != 0 => *n,
                _ => return Err("expected nonzero UINT64 step".into()),
            };
            if start <= end {
                let count = (end - start) / step;
                if count >= LIMIT as u64 {
                    return Err(limit.into());
                }
                db.work(count as usize + 1)?;
                out.extend((0..=count).map(|i| Uint64(start + i * step)));
            }
        }
        [Double(start), Double(end), rest @ ..] => {
            let (start, end) = (start.get(), end.get());
            let step = match rest {
                [] => 1.0,
                [Double(s)] => s.get(),
                _ => return Err("expected DOUBLE step".into()),
            };
            if step == 0.0 || step.is_nan() || start.is_nan() || end.is_nan() {
                return Err("invalid floating series".into());
            }
            let mut v = start;
            while if step > 0.0 { v <= end } else { v >= end } {
                if out.len() >= LIMIT {
                    return Err(limit.into());
                }
                out.push(ieee(v));
                if v == end {
                    break;
                }
                let next = start + step * out.len() as f64;
                if next == v || next.is_nan() {
                    return Err("floating series cannot advance".into());
                }
                v = next;
            }
            db.work(out.len())?;
        }
        [
            first @ Value::Numeric(n),
            last @ Value::Numeric(_),
            rest @ ..,
        ] => {
            let step = match rest {
                [] => Value::Numeric(Numeric::parse("1", n.big())?),
                [s @ Value::Numeric(_)] => s.clone(),
                _ => return Err("expected decimal step".into()),
            };
            let zero = Value::Numeric(Numeric::parse("0", n.big())?);
            if step == zero {
                return Err("expected nonzero decimal step".into());
            }
            let mut v = first.clone();
            while if step > zero { v <= *last } else { v >= *last } {
                if out.len() >= LIMIT {
                    return Err(limit.into());
                }
                db.work(1)?;
                out.push(v.clone());
                if v == *last {
                    break;
                }
                v = decimal::eval("safe_add", &[v, step.clone()])?;
                if v == Null {
                    break;
                }
            }
        }
        _ => return Err("unsupported GENERATE_ARRAY input types".into()),
    }
    Ok(Array(out))
}
#[test]
fn array_bounds_handle_large_int64_offsets_and_counts() -> ResultOf<()> {
    let mut db = Database::new(vec![Table {
        name: "array_bounds".into(),
        columns: vec![("n".into(), Type::Int64)],
        rows: vec![vec![Int(1_i64 << 32)]],
    }])?;
    let r = db.query(
        "SELECT ARRAY_SLICE([1,2],n,n), ARRAY_SLICE([1,2],0,n),
           ARRAY_FIRST_N([1,2],n), ARRAY_LAST_N([1,2],n),
           ARRAY_REMOVE_FIRST_N([1,2],n), ARRAY_REMOVE_LAST_N([1,2],n)
         FROM array_bounds",
    )?;
    let all = Array(vec![Int(1), Int(2)]);
    let empty = Array(vec![]);
    assert_eq!(
        r.rows,
        [vec![
            empty.clone(),
            all.clone(),
            all.clone(),
            all,
            empty.clone(),
            empty
        ]]
    );
    Ok(())
}

#[test]
fn generated_widths_and_bounds() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT GENERATE_ARRAY(CAST(2 AS UINT64),CAST(4 AS UINT64)),GENERATE_ARRAY(0.5,1.5,0.5),GENERATE_ARRAY(NUMERIC '1.0',NUMERIC '0.0',NUMERIC '-0.5'),GENERATE_ARRAY(BIGNUMERIC '5',BIGNUMERIC '6')")?;
    let num = |x: &str| Value::Numeric(Numeric::parse(x, false).unwrap());
    let big = |x: &str| Value::Numeric(Numeric::parse(x, true).unwrap());
    assert_eq!(
        r.rows,
        [vec![
            Array(vec![Uint64(2), Uint64(3), Uint64(4)]),
            Array(vec![ieee(0.5), ieee(1.0), ieee(1.5)]),
            Array(vec![num("1"), num("0.5"), num("0")]),
            Array(vec![big("5"), big("6")])
        ]]
    );
    assert!(db.query("SELECT GENERATE_ARRAY(1.0,5.0,0.0)").is_err());
    Ok(())
}

#[test]
fn native_with_let_bindings_and_flattened_fields() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT WITH(x AS 2,y AS x+3,x*y),WITH(r AS RAND(),r=r),WITH(a AS [1,2],ARRAY_TRANSFORM(a,x->x+ARRAY_LENGTH(a)))")?;
    assert_eq!(
        r.rows,
        [vec![Int(10), Bool(true), Array(vec![Int(3), Int(4)])]]
    );
    let r=db.query("SELECT FLATTEN([STRUCT([1,2] AS xs),STRUCT([3] AS xs)].xs),FLATTEN([STRUCT(1 AS id),STRUCT(2 AS id)].id),FLATTEN([[1],[2,3]])")?;
    assert_eq!(
        r.rows,
        [vec![
            Array(vec![Int(1), Int(2), Int(3)]),
            Array(vec![Int(1), Int(2)]),
            Array(vec![Int(1), Int(2), Int(3)])
        ]]
    );
    Ok(())
}

#[test]
#[ignore = "time prepared array and WITH projections"]
fn time_native_projections() -> ResultOf<()> {
    let table = Table {
        name: "items".into(),
        columns: vec![("k".into(), Type::Int64)],
        rows: (0..800).map(|i| vec![Int(i)]).collect(),
    };
    let mut db = Database::new(vec![table.clone()])?;
    let workloads: [(&str, &str, fn(i64) -> i64); 4] = [
        ("bind", "WITH(d AS k+3,d*d-d)", |k| (k + 3) * (k + 2)),
        (
            "filter",
            "ARRAY_LENGTH(ARRAY_FILTER([k,k+1,k+2],x->x>k))",
            |_| 2,
        ),
        ("includes", "IF(ARRAY_INCLUDES([k,k+1,k+2],x->x>k),1,0)", |_| 1),
        (
            "flatten",
            "ARRAY_LENGTH(FLATTEN([STRUCT([k,k+1] AS vals),STRUCT([k+2] AS vals)].vals))",
            |_| 3,
        ),
    ];
    for (label, expr, expected_value) in workloads {
        let expected = (0..800)
            .map(|k| vec![Int(expected_value(k))])
            .collect::<Vec<_>>();
        let plan = db.prepare(&format!("SELECT {expr} FROM items"))?;
        let mut times = Vec::with_capacity(9);
        let mut results = Vec::with_capacity(10);
        for i in 0..10 {
            let started = std::time::Instant::now();
            let result = plan.execute(std::slice::from_ref(&table))?;
            let elapsed = started.elapsed();
            if i != 0 {
                times.push(elapsed.as_nanos());
            }
            results.push(result);
        }
        for mut result in results {
            result.rows.sort_unstable();
            assert_eq!(result.rows, expected, "{label}");
        }
        times.sort_unstable();
        println!(
            "projection {label} median_ns {} range_ns {}..{}",
            times[4], times[0], times[8]
        );
    }
    Ok(())
}

#[test]
fn extended_language_overloads() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ARRAY_REDUCE([1,NULL,3],10,(x,y,i)->x+y+i, x->x*10,ignore_nulls=>TRUE), ARRAY_REDUCE([1,2,3],(x,y)->x+y), ARRAY_REDUCE([1,NULL],(x,y)->x+y,ignore_nulls=>FALSE), ARRAY_REDUCE(ARRAY<INT64>[],7,(x,y)->x+y)")?;
    assert_eq!(r.rows, [vec![Int(160), Int(6), Null, Int(7)]]);
    let r=db.query("SELECT ARRAY_REDUCE(ARRAY<INT64>[],(x,y)->x+y,x->IFNULL(x,999)),ARRAY_REDUCE(ARRAY<INT64>[NULL],(x,y)->x+y,x->IFNULL(x,999))")?;
    assert_eq!(r.rows, [vec![Null, Int(999)]]);
    let r=db.query("SELECT NULLIF(1,x->x<2),NULLIF(4,x->x<2),NULLIF(4,3),EDIT_DISTANCE(b'abc',b'ab'),RADIANS(180.0),DEGREES(PI()),RADIANS(NUMERIC '180'), DEGREES(BIGNUMERIC '0')")?;
    assert_eq!(
        r.rows,
        [vec![
            Null,
            Int(4),
            Int(4),
            Int(1),
            number(std::f64::consts::PI)?,
            number(180.0)?,
            Value::Numeric(Numeric::parse("3.141592654", false)?),
            Value::Numeric(Numeric::parse("0", true)?)
        ]]
    );
    let r =
        db.query("SELECT x AS v,v+1 AS n,n||'_' 'ok' AS msg, DECIMAL '1.5' FROM UNNEST([1]) x")?;
    assert_eq!(
        r.rows,
        [vec![
            Int(1),
            Int(2),
            Text("2_ok".into()),
            Value::Numeric(Numeric::parse("1.5", false)?)
        ]]
    );
    Ok(())
}
