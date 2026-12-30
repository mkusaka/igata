//! Preserve the analyzer's integer and floating widths in literals,
//! casts, binary codecs, JSON conversions and query output.
use super::*;

const OUT: &str = "numeric cast out of range";
pub(super) fn float(x: f32) -> Value {
    let Double(d) = ieee(f64::from(x)) else {
        unreachable!()
    };
    Float32(d)
}
pub(super) fn decode(bytes: &[u8]) -> ResultOf<Value> {
    let x = match bytes {
        [] => 0.0,
        [13, b @ ..] if b.len() == 4 => f32::from_le_bytes(b.try_into().unwrap()),
        _ => return Err("invalid FLOAT literal".into()),
    };
    Ok(float(x))
}
pub(super) fn integer(v: &Value) -> Option<i128> {
    match v {
        Int(x) => Some((*x).into()),
        Int32(x) => Some((*x).into()),
        Uint32(x) => Some((*x).into()),
        Uint64(x) => Some((*x).into()),
        _ => None,
    }
}
pub(super) fn cast(v: Value, ty: Type) -> ResultOf<Value> {
    if let Type::Float32 = ty {
        let x = match v {
            Text(t) => return t.parse().map(float).map_err(|_| OUT.into()),
            Double(x) | Float32(x) => x.get(),
            Value::Numeric(n) => n.to_string().parse().map_err(|_| OUT)?,
            _ => integer(&v).ok_or(OUT)? as f64,
        };
        let small = x as f32;
        if x.is_finite() && !small.is_finite() {
            return Err(OUT.into());
        }
        return Ok(float(small));
    }
    if let Float32(d) = v
        && !matches!(ty, Type::Int32 | Type::Uint32 | Type::Uint64)
    {
        return super::cast(Double(d), ty);
    }
    let n = match &v {
        Text(t) => t.parse::<i128>().map_err(|_| OUT)?,
        Double(d) | Float32(d) if d.get().is_finite() => d.get().round() as i128,
        Value::Numeric(n) => {
            let Value::Numeric(q) = decimal::eval("round", &[Value::Numeric(n.clone())])? else {
                return Err(OUT.into());
            };
            q.to_string().parse().map_err(|_| OUT)?
        }
        Bool(b) => i128::from(*b),
        _ => integer(&v).ok_or(OUT)?,
    };
    Ok(match ty {
        Type::Int32 => Int32(n.try_into().map_err(|_| OUT)?),
        Type::Int64 => Int(n.try_into().map_err(|_| OUT)?),
        Type::Uint32 => Uint32(n.try_into().map_err(|_| OUT)?),
        Type::Uint64 => Uint64(n.try_into().map_err(|_| OUT)?),
        Type::Bool => Bool(n != 0),
        Type::String => Text(n.to_string()),
        Type::Double => number(n as f64)?,
        Type::Numeric | Type::BigNumeric => {
            Value::Numeric(Numeric::parse(&n.to_string(), ty == Type::BigNumeric)?)
        }
        _ => return Err("unsupported numeric cast".into()),
    })
}

pub(super) fn operation(name: &str, args: &[Value]) -> Option<ResultOf<Value>> {
    let op = name
        .strip_prefix("safe_")
        .unwrap_or(name)
        .trim_start_matches('$');
    if let [a, b] = args
        && let (Some(a), Some(b)) = (integer(a), integer(b))
    {
        let cmp = match op {
            "equal" | "is_not_distinct_from" => Some(a == b),
            "not_equal" | "is_distinct_from" => Some(a != b),
            "less" => Some(a < b),
            "less_or_equal" => Some(a <= b),
            "greater" => Some(a > b),
            "greater_or_equal" => Some(a >= b),
            _ => None,
        };
        if let Some(result) = cmp {
            return Some(Ok(Bool(result)));
        }
    }
    if let [Uint64(a), Uint64(b)] = args {
        let result = match op {
            "add" => a.checked_add(*b),
            "subtract" => {
                return Some(match i64::try_from(i128::from(*a) - i128::from(*b)) {
                    Ok(n) => Ok(Int(n)),
                    Err(_) if name.starts_with("safe_") => Ok(Null),
                    Err(_) => Err(OUT.into()),
                });
            }
            "multiply" => a.checked_mul(*b),
            "div" => a.checked_div(*b),
            "mod" => a.checked_rem(*b),
            "bitwise_or" => Some(*a | *b),
            "bitwise_and" => Some(*a & *b),
            "bitwise_xor" => Some(*a ^ *b),
            _ => return None,
        };
        return Some(match result {
            Some(n) => Ok(Uint64(n)),
            None if name.starts_with("safe_") => Ok(Null),
            None => Err("UINT64 arithmetic error".into()),
        });
    }
    if let [Uint64(n)] = args {
        return Some(Ok(match op {
            "abs" => Uint64(*n),
            "sign" => Uint64(u64::from(*n != 0)),
            "bitwise_not" => Uint64(!n),
            "bit_count" => Int(n.count_ones().into()),
            _ => return None,
        }));
    }
    None
}

#[test]
fn guest_width_literals() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT CAST(-2147483648 AS INT32),CAST(4294967295 AS UINT32), CAST('18446744073709551615' AS UINT64),CAST(1.25 AS FLOAT),CAST(CAST(5 AS UINT64) AS STRING)")?;
    assert_eq!(
        r.rows,
        [vec![
            Int32(i32::MIN),
            Uint32(u32::MAX),
            Uint64(u64::MAX),
            float(1.25),
            Text("5".into())
        ]]
    );
    Ok(())
}

#[test]
fn guest_width_json_and_bits() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT UINT64(JSON '18446744073709551615'), LAX_INT32(JSON '\"12\"'), UINT32_ARRAY(JSON '[0,42]'),LAX_UINT32(JSON '-1'),FLOAT32(JSON '1.25')")?;
    assert_eq!(
        r.rows,
        [vec![
            Uint64(u64::MAX),
            Int32(12),
            Array(vec![Uint32(0), Uint32(42)]),
            Null,
            float(1.25)
        ]]
    );
    let r=db.query("SELECT BIT_CAST_TO_UINT64(-1), BIT_CAST_TO_INT32(BIT_CAST_TO_BYTES(CAST(-123 AS INT32))),BIT_CAST_TO_FLOAT(BIT_CAST_TO_BYTES(CAST(1.25 AS FLOAT)))")?;
    assert_eq!(r.rows, [vec![Uint64(u64::MAX), Int32(-123), float(1.25)]]);
    Ok(())
}
#[test]
fn guest_width_column_aggregate() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TABLE widths(i UINT64); INSERT widths VALUES(CAST(1 AS UINT64)),(CAST(3 AS UINT64)); SELECT SUM(i),AVG(i),MAX(i),COUNTIF(i>2) FROM widths;")?;
    assert_eq!(r.rows, [vec![Uint64(4), number(2.0)?, Uint64(3), Int(1)]]);
    Ok(())
}
