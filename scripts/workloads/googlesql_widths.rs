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
// Match the guest's RoundTripFloatToString and RoundTripDoubleToString.
fn floating_string(value: f64, single_precision: bool) -> String {
    if value == 0.0 {
        return "0".into();
    }
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() { "-inf" } else { "inf" }.into();
    }

    let digits = if single_precision { 6 } else { 15 };
    // Near f64::MAX a low-precision decimal can exceed the representable
    // range. The guest skips its short-format probe in that region.
    const DOUBLE_PRECISION_CHECK_MAX: f64 = f64::MAX / 1.000000000000001;
    if single_precision || value.abs() <= DOUBLE_PRECISION_CHECK_MAX {
        let short = printer::float(value, 'g', digits, false);
        let parsed = if single_precision {
            short.parse::<f32>().ok().map(f64::from)
        } else {
            short.parse::<f64>().ok()
        };
        if parsed == Some(value) {
            return short;
        }
    }
    printer::float(value, 'g', digits + 2, false)
}

pub(super) fn double_string(value: f64) -> String {
    floating_string(value, false)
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
    if let Float32(d) = v {
        if ty == Type::String {
            return Ok(Text(floating_string(d.get(), true)));
        }
        if !matches!(ty, Type::Int32 | Type::Uint32 | Type::Uint64) {
            return super::cast(Double(d), ty);
        }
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
    if op == "between"
        && let [value, lower, upper] = args
        && let Some(x) = integer(value)
    {
        let lo = integer(lower);
        let hi = integer(upper);
        return Some(Ok(
            if lo.is_some_and(|l| x < l) || hi.is_some_and(|h| x > h) {
                Bool(false)
            } else if lo.is_none() || hi.is_none() {
                Null
            } else {
                Bool(true)
            },
        ));
    }
    if matches!(op, "bitwise_left_shift" | "bitwise_right_shift")
        && let [v, Int(count)] = args
    {
        if *count < 0 {
            return Some(Err("negative shift count".into()));
        }
        let n = u32::try_from(*count).unwrap_or(u32::MAX);
        let shift = |x: u64| {
            if op == "bitwise_left_shift" {
                x.checked_shl(n)
            } else {
                x.checked_shr(n)
            }
            .unwrap_or(0)
        };
        return Some(Ok(match v {
            Uint64(x) => Uint64(shift(*x)),
            Uint32(x) => Uint32(shift(u64::from(*x)) as u32),
            Int32(x) => Int32(shift(u64::from(*x as u32)) as i32),
            _ => return None,
        }));
    }
    if let [Int32(x)] = args {
        return Some(Ok(match op {
            "abs" => match x.checked_abs() {
                Some(y) => Int32(y),
                None => return Some(Err(OUT.into())),
            },
            "sign" => Int32(x.signum()),
            "negate" => x.checked_neg().map_or(Null, Int32),
            "unary_minus" => match x.checked_neg() {
                Some(y) => Int32(y),
                None => return Some(Err(OUT.into())),
            },
            "bit_count" => Int(x.count_ones().into()),
            "bitwise_not" => Int32(!x),
            _ => return None,
        }));
    }
    if let [Uint32(x)] = args {
        return Some(Ok(match op {
            "abs" => Uint32(*x),
            "sign" => Uint32(u32::from(*x != 0)),
            "bitwise_not" => Uint32(!x),
            _ => return None,
        }));
    }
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
    if matches!(op, "bitwise_or" | "bitwise_and" | "bitwise_xor") {
        let apply = |a: u32, b: u32| match op {
            "bitwise_or" => a | b,
            "bitwise_and" => a & b,
            _ => a ^ b,
        };
        match args {
            [Int32(a), Int32(b)] => return Some(Ok(Int32(apply(*a as u32, *b as u32) as i32))),
            [Uint32(a), Uint32(b)] => return Some(Ok(Uint32(apply(*a, *b)))),
            _ => (),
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

#[test]
fn width_unary_and_bitwise() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ABS(CAST(-17 AS INT32)), SIGN(CAST(7 AS UINT32)), CAST(-1 AS INT32)>>1, CAST(1 AS UINT32)<<32, CAST(1 AS UINT64)<<63, BIT_COUNT(CAST(-2 AS INT32)), CAST(2 AS INT32)|CAST(1 AS INT32),SAFE_NEGATE(CAST(-2147483648 AS INT32))")?;
    assert_eq!(
        r.rows,
        [vec![
            Int32(17),
            Uint32(1),
            Int32(i32::MAX),
            Uint32(0),
            Uint64(1 << 63),
            Int(31),
            Int32(3),
            Null
        ]]
    );
    let r=db.query("SELECT CAST(1 AS UINT64) BETWEEN -1 AND 5, CAST(1 AS UINT64) BETWEEN 2 AND 5, ZEROIFNULL(CAST(NULL AS UINT32)), NULLIFZERO(CAST(0 AS FLOAT))")?;
    assert_eq!(r.rows, [vec![Bool(true), Bool(false), Uint32(0), Null]]);
    Ok(())
}
#[test]
fn width_float_and_vectors() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT CEIL(CAST(1.25 AS FLOAT)), ROUND(CAST(-1.5 AS FLOAT)), IEEE_DIVIDE(CAST(3 AS FLOAT),CAST(2 AS FLOAT)), L2_NORM(ARRAY<FLOAT>[3,4]),ARRAY_SUM(ARRAY<UINT32>[2,3]),ARRAY_AVG(ARRAY<INT32>[1,2])")?;
    assert_eq!(
        r.rows,
        [vec![
            float(2.),
            float(-2.),
            float(1.5),
            number(5.)?,
            Uint64(5),
            number(1.5)?
        ]]
    );
    let r =
        db.query("SELECT ELEMENTWISE_SUM(ARRAY<UINT64>[2,3]),ELEMENTWISE_AVG(ARRAY<FLOAT>[1,2]) FROM UNNEST([1])")?;
    assert_eq!(
        r.rows,
        [vec![
            Array(vec![Uint64(2), Uint64(3)]),
            Array(vec![number(1.)?, number(2.)?])
        ]]
    );
    Ok(())
}

#[test]
fn float_to_string_matches_guest_float_width() -> ResultOf<()> {
    // Expected strings follow C %g at precision 6, falling back to 8
    // when reading the first format as FLOAT would change its value.
    let cases = [
        (0.1_f32, "0.1"),
        (1.0000001, "1.0000001"),
        (0.0001, "0.0001"),
        (0.00001, "1e-05"),
        (0.00009999999, "9.999999e-05"),
        (999_999.0, "999999"),
        (999_999.94, "999999.94"),
        (1_000_000.0, "1e+06"),
        (f32::MAX, "3.4028235e+38"),
        (f32::MIN_POSITIVE, "1.1754944e-38"),
        (f32::from_bits(1), "1.4013e-45"),
        (0.0, "0"),
        (-0.0, "0"),
        (f32::INFINITY, "inf"),
        (f32::NEG_INFINITY, "-inf"),
        (f32::from_bits(0x7fc0_0000), "nan"),
        (f32::from_bits(0xffc0_0000), "nan"),
    ];
    let mut db = Database::new(vec![Table {
        name: "float_casts".into(),
        columns: vec![("id".into(), Type::Int64), ("f".into(), Type::Float32)],
        rows: cases
            .iter()
            .enumerate()
            .map(|(i, &(value, _))| vec![Int(i as i64), float(value)])
            .collect(),
    }])?;
    let result = db.query("SELECT CAST(f AS STRING) FROM float_casts ORDER BY id")?;
    let expected = cases.map(|(_, text)| vec![Text(text.into())]);
    assert_eq!(result.rows, expected);
    assert_eq!(
        floating_string(f64::from_bits(0xfff8_0000_0000_0000), true),
        "nan"
    );
    Ok(())
}

#[test]
fn double_to_string_matches_guest_double_width() -> ResultOf<()> {
    let cases = [
        (0.1, "0.1"),
        (1.0000000000000002, "1.0000000000000002"),
        (0.0001, "0.0001"),
        (0.00001, "1e-05"),
        (1e14, "100000000000000"),
        (1e15, "1e+15"),
        (1.123e25, "1.123e+25"),
        (f64::MIN_POSITIVE, "2.2250738585072014e-308"),
        (f64::from_bits(1), "4.94065645841247e-324"),
        (f64::from_bits(0x7fef_ffff_ffff_fff5), "1.7976931348623137e+308"),
        (f64::from_bits(0x7fef_ffff_ffff_fff6), "1.7976931348623139e+308"),
        (f64::MAX, "1.7976931348623157e+308"),
        (0.0, "0"),
        (-0.0, "0"),
        (f64::INFINITY, "inf"),
        (f64::NEG_INFINITY, "-inf"),
        (f64::from_bits(0x7ff8_0000_0000_0000), "nan"),
        (f64::from_bits(0xfff8_0000_0000_0000), "nan"),
    ];
    let mut db = Database::new(vec![Table {
        name: "double_casts".into(),
        columns: vec![("id".into(), Type::Int64), ("d".into(), Type::Double)],
        rows: cases
            .iter()
            .enumerate()
            .map(|(i, &(value, _))| vec![Int(i as i64), ieee(value)])
            .collect(),
    }])?;
    let result = db.query("SELECT CAST(d AS STRING) FROM double_casts ORDER BY id")?;
    let expected = cases.map(|(_, text)| vec![Text(text.into())]);
    assert_eq!(result.rows, expected);
    Ok(())
}

pub(super) fn bit_aggregate(name: &str, a: &Value, b: &Value, pad: bool) -> ResultOf<Value> {
    macro_rules! combine {
        ($a:expr,$b:expr) => {
            match name {
                "bit_and" => $a & $b,
                "bit_or" => $a | $b,
                _ => $a ^ $b,
            }
        };
    }
    Ok(match (a, b) {
        (Null, v) | (v, Null) => v.clone(),
        (Int(x), Int(y)) => Int(combine!(x, y)),
        (Int32(x), Int32(y)) => Int32(combine!(x, y)),
        (Uint32(x), Uint32(y)) => Uint32(combine!(x, y)),
        (Uint64(x), Uint64(y)) => Uint64(combine!(x, y)),
        (Bytes(x), Bytes(y)) => {
            if !pad && x.len() != y.len() {
                return Err("mismatched BYTES aggregate lengths".into());
            }
            let mut out = Vec::with_capacity(x.len().max(y.len()));
            out.extend(x.iter().zip(y).map(|(a, b)| combine!(a, b)));
            let tail = if x.len() > y.len() {
                &x[y.len()..]
            } else {
                &y[x.len()..]
            };
            if name == "bit_and" {
                out.resize(out.len() + tail.len(), 0)
            } else {
                out.extend_from_slice(tail)
            }
            Bytes(out)
        }
        _ => return Err("invalid bitwise aggregate arguments".into()),
    })
}
#[test]
fn width_bit_aggregate_modes() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT BIT_AND(CAST(n AS INT32)),BIT_OR(CAST(n AS UINT32)),BIT_XOR(CAST(n AS UINT64)) FROM UNNEST([3,5]) n")?;
    assert_eq!(r.rows, [vec![Int32(1), Uint32(7), Uint64(6)]]);
    let r=db.query(r"SELECT BIT_AND(n,mode=>'PAD'),BIT_OR(n,mode=>'PAD'),BIT_XOR(n,mode=>'PAD') FROM UNNEST([b'\x03\x07',b'\x05']) n")?;
    assert_eq!(
        r.rows,
        [vec![
            Bytes(vec![1, 0]),
            Bytes(vec![7, 7]),
            Bytes(vec![6, 7])
        ]]
    );
    assert!(
        db.query("SELECT BIT_AND(n) FROM UNNEST([b'x',b'xy']) n")
            .is_err()
    );
    let r=db.query("SELECT BIT_OR(CAST(n AS UINT32)) OVER (ORDER BY n ROWS BETWEEN 1 PRECEDING AND CURRENT ROW) FROM UNNEST([1,2,4]) n")?;
    assert_eq!(r.rows, [vec![Uint32(1)], vec![Uint32(3)], vec![Uint32(6)]]);
    Ok(())
}
#[test]
fn width_temporal_and_bytes_overloads() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query(r"SELECT STRING(DATE '2001-02-03'),STRING(TIME '04:05:06'),STRING(DATETIME '2001-02-03 04:05:06'),UPPER(b'ab\xfe'),LOWER(b'XY\xfe'),UNIX_MICROS(TIMESTAMP_FROM_UNIX_SECONDS(CAST(10 AS UINT64))),UNIX_SECONDS(PARSE_TIMESTAMP('%Y','1970',precision=>6,timezone=>'UTC'))")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("2001-02-03".into()),
            Text("04:05:06".into()),
            Text("2001-02-03 04:05:06".into()),
            Bytes(vec![65, 66, 254]),
            Bytes(vec![120, 121, 254]),
            Int(10000000),
            Int(0)
        ]]
    );
    Ok(())
}

// Exercise analyzer resolution and verify the native return variant for
// each concrete signature. Other tests check values and error behavior.
#[test]
fn typed_overload_matrix() -> ResultOf<()> {
    let cases = include_str!("overloads.tsv");
    let mut db = Database::new(vec![])?;
    let mut checked = 0;
    let mut failures = vec![];
    for (i, line) in cases.lines().enumerate() {
        if i > 0 && i % 150 == 0 {
            db = Database::new(vec![])?
        }
        let (sql, expected) = line.split_once('\t').ok_or("invalid overload fixture")?;
        let result = match db.query(sql) {
            Ok(result) => result,
            Err(e) => {
                failures.push(format!("{sql}: {e}"));
                continue;
            }
        };
        let Some(value) = result
            .rows
            .iter()
            .filter_map(|r| r.first())
            .find(|v| **v != Null)
        else {
            failures.push(format!("{sql}: no non-NULL result"));
            continue;
        };
        let actual = match value {
            Null => unreachable!(),
            Bool(_) => "BOOL",
            Int(_) => "INT64",
            Int32(_) => "INT32",
            Uint32(_) => "UINT32",
            Uint64(_) => "UINT64",
            Float32(_) => "FLOAT",
            Enum { .. } => "ENUM",
            Uuid(_) => "UUID",
            Proto(_) | Message(_) => "PROTO",
            Array(_) => "ARRAY",
            Vector(_) => "VECTOR",
            Variant(_) => "VARIANT",
            Struct(_) => "STRUCT",
            Double(_) => "DOUBLE",
            Timestamp(_) => "TIMESTAMP",
            Interval(_) => "INTERVAL",
            Range(_) => "RANGE",
            Map(_) => "MAP",
            Time(_) => "TIME",
            DateTime(_) => "DATETIME",
            Date(_) => "DATE",
            Json(_) => "JSON",
            Geography(_) => "GEOGRAPHY",
            Numeric(n) => {
                if n.big() {
                    "BIGNUMERIC"
                } else {
                    "NUMERIC"
                }
            }
            Bytes(_) => "BYTES",
            Text(_) => "STRING",
        };
        if !expected.starts_with('<') && expected != "ANY TYPE" && !expected.starts_with(actual) {
            failures.push(format!("{sql}: expected {expected}, found {actual}"));
        }
        checked += 1;
    }
    if !failures.is_empty() {
        return Err(failures.join(" | "));
    }
    assert_eq!(checked, 995);
    Ok(())
}
