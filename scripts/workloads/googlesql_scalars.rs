//! Additional builtins. Overloads and implicit casts come from the guest.
use super::*;

pub(super) fn supported(name: &str) -> bool {
    matches!(
        name,
        "safe_add"
            | "error"
            | "iferror"
            | "iserror"
            | "nulliferror"
            | "cot"
            | "coth"
            | "csc"
            | "csch"
            | "sec"
            | "sech"
            | "cbrt"
            | "pi"
            | "pi_numeric"
            | "pi_bignumeric"
            | "safe_subtract"
            | "safe_multiply"
            | "safe_negate"
            | "safe_divide"
            | "sign"
            | "least"
            | "greatest"
            | "trunc"
            | "log"
            | "ln"
            | "log10"
            | "exp"
            | "radians"
            | "degrees"
            | "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "atan2"
            | "sinh"
            | "cosh"
            | "tanh"
            | "asinh"
            | "acosh"
            | "atanh"
            | "ieee_divide"
            | "is_inf"
            | "is_nan"
            | "range_bucket"
            | "bit_count"
            | "$bitwise_or"
            | "$bitwise_and"
            | "$bitwise_xor"
            | "$bitwise_not"
            | "$bitwise_left_shift"
            | "$bitwise_right_shift"
            | "strpos"
            | "instr"
            | "ascii"
            | "chr"
            | "byte_length"
            | "code_points_to_string"
            | "to_code_points"
            | "translate"
            | "initcap"
            | "lpad"
            | "rpad"
            | "left"
            | "right"
            | "repeat"
            | "date"
            | "date_add"
            | "date_sub"
            | "date_diff"
            | "date_trunc"
            | "last_day"
            | "generate_date_array"
    )
}

fn repeat_size(n: i64) -> ResultOf<usize> {
    usize::try_from(n).map_err(|_| "negative length".into())
}

fn code(n: i64) -> ResultOf<char> {
    u32::try_from(n)
        .ok()
        .and_then(char::from_u32)
        .ok_or_else(|| "invalid Unicode code point".into())
}

fn find(s: &str, pat: &str, pos: i64, n: i64, db: &Execution<'_>) -> ResultOf<Value> {
    if pos == 0 || n <= 0 {
        return Err("invalid INSTR argument".into());
    }
    if pos.unsigned_abs() > s.len() as u64 + 1 || n as u64 > s.len() as u64 + 1 {
        return Ok(Int(0));
    }
    // INSTR counts overlapping occurrences and addresses characters,
    // including when scanning from the end.
    db.work(s.len().saturating_add(1).saturating_mul(pat.len().max(1)))?;
    let mut hits = 0;
    let mut count = |i: usize| -> bool {
        if s[i..].starts_with(pat) {
            hits += 1;
        }
        hits == n
    };
    let offset = if pos > 0 {
        s.char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(s.len()))
            .skip((pos - 1) as usize)
            .find(|i| count(*i))
    } else {
        s.char_indices()
            .rev()
            .skip((-pos - 1) as usize)
            .map(|(i, _)| i)
            .find(|i| count(*i))
    };
    Ok(Int(offset.map_or(0, |i| s[..i].chars().count() as i64 + 1)))
}

fn round(v: f64, p: i64, truncate: bool) -> ResultOf<Value> {
    if !v.is_finite() {
        return Ok(ieee(v));
    }
    if p > 308 {
        return number(v);
    }
    if p < -308 {
        return number(0.0);
    }
    let scale = 10f64.powi(p.unsigned_abs() as i32);
    let scaled = if p < 0 { v / scale } else { v * scale };
    if !scaled.is_finite() {
        return number(v);
    }
    let integral = if truncate {
        scaled.trunc()
    } else {
        scaled.round()
    };
    number(if p < 0 {
        integral * scale
    } else {
        integral / scale
    })
}

pub(super) fn eval(name: &str, args: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    Ok(match (name, args) {
        (
            "radians" | "degrees" | "ln" | "log" | "log10" | "exp" | "pow",
            [Value::Numeric(_), ..],
        ) => {
            return decimal::eval(name, args);
        }
        ("pi", []) => number(std::f64::consts::PI)?,
        ("pi_numeric" | "pi_bignumeric", []) => Value::Numeric(Numeric::parse(
            "3.14159265358979323846264338327950288419716939937510",
            name == "pi_bignumeric",
        )?),
        ("error", [Text(s)]) => return Err(s.clone()),
        ("safe_add", [Int(a), Int(b)]) => a.checked_add(*b).map_or(Null, Int),
        ("safe_subtract", [Int(a), Int(b)]) => a.checked_sub(*b).map_or(Null, Int),
        ("safe_multiply", [Int(a), Int(b)]) => a.checked_mul(*b).map_or(Null, Int),
        ("safe_negate", [Int(a)]) => a.checked_neg().map_or(Null, Int),
        ("safe_negate", [Double(a)]) => ieee(-a.get()),
        (
            "safe_add" | "safe_subtract" | "safe_multiply" | "safe_divide",
            [Double(a), Double(b)],
        ) => {
            let (a, b) = (a.get(), b.get());
            if name == "safe_divide" && b == 0.0 {
                return Ok(Null);
            }
            arithmetic(
                match name {
                    "safe_add" => a + b,
                    "safe_subtract" => a - b,
                    "safe_multiply" => a * b,
                    _ => a / b,
                },
                args,
            )
            .unwrap_or(Null)
        }
        ("sign", [Int(v)]) => Int(v.signum()),
        ("sign", [Double(v)]) => ieee(if v.get() == 0.0 {
            0.0
        } else {
            v.get().signum()
        }),
        ("least" | "greatest", values) if values.iter().any(nan) => ieee(f64::NAN),
        ("least", values) => values.iter().min().cloned().unwrap_or(Null),
        ("greatest", values) => values.iter().max().cloned().unwrap_or(Null),
        ("trunc", [Double(v)]) => ieee(v.get().trunc()),
        ("trunc" | "round", [Double(v), Int(p)]) => round(v.get(), *p, name == "trunc")?,
        ("log", [Double(x), Double(base)])
            if x.get() > 0.0 && base.get() > 0.0 && base.get() != 1.0 =>
        {
            number(x.get().log(base.get()))?
        }
        ("log", [Double(_), Double(_)]) => return Err("invalid logarithm arguments".into()),
        ("atan2", [Double(y), Double(x)]) => number(y.get().atan2(x.get()))?,
        ("ieee_divide", [Double(a), Double(b)]) => ieee(a.get() / b.get()),
        ("is_inf", [Double(a)]) => Bool(a.get().is_infinite()),
        ("is_nan", [Double(a)]) => Bool(a.get().is_nan()),
        ("bit_count", [Int(n)]) => Int(n.count_ones().into()),
        ("$bitwise_or", [Int(a), Int(b)]) => Int(a | b),
        ("$bitwise_and", [Int(a), Int(b)]) => Int(a & b),
        ("$bitwise_xor", [Int(a), Int(b)]) => Int(a ^ b),
        ("$bitwise_not", [Int(n)]) => Int(!n),
        ("$bitwise_left_shift" | "$bitwise_right_shift", [Int(x), Int(b)]) => Int(if *b < 0 {
            return Err("negative bit shift".into());
        } else if *b >= 64 {
            0
        } else if name == "$bitwise_right_shift" {
            ((*x as u64) >> b) as i64
        } else {
            x << b
        }),
        ("range_bucket", [x, Array(bounds)]) => {
            db.work(bounds.len())?;
            if nan(x) {
                return Ok(Null);
            }
            if bounds.iter().any(nan) || bounds.first() == Some(&Null) || !bounds.is_sorted() {
                return Err("invalid RANGE_BUCKET boundaries".into());
            }
            Int(bounds.partition_point(|v| v <= x) as i64)
        }
        ("byte_length", [Text(s)]) => Int(s.len() as i64),
        ("ascii", [Text(s)]) => Int(s.as_bytes().first().copied().unwrap_or(0).into()),
        ("chr", [Int(0)]) => Text(String::new()),
        ("chr", [Int(n)]) => Text(code(*n)?.to_string()),
        ("code_points_to_string", [Array(points)]) => {
            let mut out = String::new();
            for v in points {
                match v {
                    Null => return Ok(Null),
                    Int(0) => (),
                    Int(n) => out.push(code(*n)?),
                    _ => return Err("invalid code point array".into()),
                }
            }
            Text(out)
        }
        ("to_code_points", [Text(s)]) => {
            db.bytes(
                s.chars()
                    .count()
                    .saturating_mul(std::mem::size_of::<Value>()),
            )?;
            Array(s.chars().map(|c| Int(i64::from(c as u32))).collect())
        }
        ("repeat", [Text(s), Int(n)]) => {
            let n = repeat_size(*n)?;
            db.bytes(n.saturating_mul(s.len()))?;
            Text(if s.is_empty() {
                String::new()
            } else {
                s.repeat(n)
            })
        }
        ("left", [Text(s), Int(n)]) => Text(s.chars().take(repeat_size(*n)?).collect()),
        ("right", [Text(s), Int(n)]) => Text(
            s.chars()
                .skip(s.chars().count().saturating_sub(repeat_size(*n)?))
                .collect(),
        ),
        ("strpos" | "instr", [Text(s), Text(pattern), rest @ ..]) => {
            let (pos, n) = match rest {
                [] => (1, 1),
                [Int(pos)] => (*pos, 1),
                [Int(pos), Int(n)] => (*pos, *n),
                _ => return Err("invalid INSTR arguments".into()),
            };
            find(s, pattern, pos, n, db)?
        }
        ("lpad" | "rpad", [Text(s), Int(n), rest @ ..]) => {
            let n = repeat_size(*n)?;
            let pat = match rest {
                [] => " ",
                [Text(p)] if !p.is_empty() => p,
                _ => return Err("empty pad pattern".into()),
            };
            db.bytes(n.saturating_mul(4))?;
            let value: String = s.chars().take(n).collect();
            let pad: String = pat
                .chars()
                .cycle()
                .take(n - value.chars().count())
                .collect();
            Text(if name == "lpad" {
                pad + &value
            } else {
                value + &pad
            })
        }
        ("trim" | "ltrim" | "rtrim", [Text(s), Text(set)]) => {
            let chars: BTreeSet<_> = set.chars().collect();
            let pred = |c| chars.contains(&c);
            Text(
                match name {
                    "ltrim" => s.trim_start_matches(pred),
                    "rtrim" => s.trim_end_matches(pred),
                    _ => s.trim_matches(pred),
                }
                .into(),
            )
        }
        ("translate", [Text(s), Text(from), Text(to)]) => {
            let mut mapping = BTreeMap::new();
            let mut output = to.chars();
            for c in from.chars() {
                if mapping.insert(c, output.next()).is_some() {
                    return Err("duplicate source character".into());
                }
            }
            Text(
                s.chars()
                    .filter_map(|c| mapping.get(&c).copied().unwrap_or(Some(c)))
                    .collect(),
            )
        }
        ("initcap", [Text(s), rest @ ..]) => {
            let mut initial = true;
            let mut output = String::new();
            for c in s.chars() {
                let split = match rest {
                    [] => c.is_whitespace() || r#"[](){}|/\<>!?@#$%^&*_-+=~,:;."#.contains(c),
                    [Text(chars)] => chars.contains(c),
                    _ => return Err("invalid delimiters".into()),
                };
                if split {
                    output.push(c)
                } else if initial {
                    output.extend(c.to_uppercase())
                } else {
                    output.extend(c.to_lowercase())
                }
                initial = split;
            }
            Text(output)
        }
        ("date", [Int(y), Int(m), Int(d)]) => Date(CivilDate::build(*y, *m, *d)?),
        ("date", [Text(s)]) => Date(s.parse()?),
        ("date", [Date(d)]) => Date(*d),
        ("date_add" | "date_sub", [Date(d), Int(n), Enum { number: part, .. }]) => Date(d.add(
            if name == "date_add" {
                *n
            } else {
                n.checked_neg().ok_or("invalid date interval")?
            },
            *part,
        )?),
        ("date_diff", [Date(a), Date(b), Enum { number: part, .. }]) => Int(a.diff(*b, *part)?),
        ("date_trunc" | "last_day", [Date(d), Enum { number: part, .. }]) => {
            Date(d.truncate(*part, name == "last_day")?)
        }
        ("last_day", [Date(d)]) => Date(d.truncate(2, true)?),
        ("generate_date_array", [Date(first), Date(end), rest @ ..]) => {
            let (step, part) = match rest {
                [] => (1, 3),
                [Int(n), Enum { number: part, .. }] if *n != 0 => (*n, *part),
                _ => return Err("invalid date step".into()),
            };
            let mut result = vec![];
            let mut day = *first;
            while if step > 0 { day <= *end } else { day >= *end } {
                if result.len() >= 1_000_000 {
                    return Err("date array limit exceeded".into());
                }
                result.push(Date(day));
                if day == *end {
                    break;
                }
                let Ok(next) = day.add(step, part) else { break };
                day = next;
            }
            Array(result)
        }
        (_, [Double(x)]) => {
            let x = x.get();
            arithmetic(
                match name {
                    "log" | "ln" => x.ln(),
                    "log10" => x.log10(),
                    "exp" => x.exp(),
                    "cbrt" => x.cbrt(),
                    "sec" => x.cos().recip(),
                    "sech" => x.cosh().recip(),
                    "csc" => x.sin().recip(),
                    "csch" => x.sinh().recip(),
                    "cot" => x.tan().recip(),
                    "coth" => x.tanh().recip(),
                    "radians" => x.to_radians(),
                    "degrees" => x.to_degrees(),
                    "sin" => x.sin(),
                    "cos" => x.cos(),
                    "tan" => x.tan(),
                    "asin" => x.asin(),
                    "acos" => x.acos(),
                    "atan" => x.atan(),
                    "sinh" => x.sinh(),
                    "cosh" => x.cosh(),
                    "tanh" => x.tanh(),
                    "asinh" => x.asinh(),
                    "acosh" => x.acosh(),
                    "atanh" => x.atanh(),
                    _ => return Err(format!("unsupported function {name}")),
                },
                args,
            )?
        }
        _ => return Err(format!("unsupported function {name}")),
    })
}

#[test]
fn scalar_math_and_safe_mode() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let q = "SELECT SAFE_DIVIDE(1,0),SAFE.SQRT(-1), SAFE_ADD(9223372036854775807,1),SIGN(-2),GREATEST(3,2),LEAST(3,2),TRUNC(12.39,1),ROUND(14.5,-1),LOG(8,2),SIN(0),LN(1),BIT_COUNT(-1),(-1>>63),1<<64, 7&3,~0,RANGE_BUCKET(2,[1,2,2,3])";
    assert_eq!(
        db.query(q)?.rows,
        [vec![
            Null,
            Null,
            Null,
            Int(-1),
            Int(3),
            Int(2),
            number(12.3)?,
            number(10.)?,
            number(3.)?,
            number(0.)?,
            number(0.)?,
            Int(64),
            Int(1),
            Int(0),
            Int(3),
            Int(-1),
            Int(3)
        ]]
    );
    assert!(db.query("SELECT SAFE.SQRT(1/0)").is_err());
    assert!(
        db.query("SELECT SAFE.REPEAT('x',9223372036854775807)")
            .is_err()
    );
    Ok(())
}
#[test]
fn scalar_unicode_text() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let q = "SELECT INSTR('абаба','аба',1,2), INSTR('абаба','аба',-1,2),STRPOS('aé','é'),BYTE_LENGTH('aé'),LEFT('λ🚀!',2), RIGHT('abc',2),REPEAT('λ',2),LPAD('λ',4,'ab'),RPAD('λ',4,'ab'), TRANSLATE('abc','ac','x'),TRIM('xxabcxx','x'),CODE_POINTS_TO_STRING(TO_CODE_POINTS('λ🚀')),CHR(65),INITCAP('HELLO WORLD')";
    let texts = [
        "λ🚀",
        "bc",
        "λλ",
        "abaλ",
        "λaba",
        "xb",
        "abc",
        "λ🚀",
        "A",
        "Hello World",
    ];
    let mut expected = vec![Int(3), Int(1), Int(2), Int(3)];
    expected.extend(texts.into_iter().map(|s| Text(s.into())));
    assert_eq!(db.query(q)?.rows, [expected]);
    Ok(())
}
#[test]
fn scalar_dates_and_iso_boundaries() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let q = "SELECT DATE_ADD(DATE(2024,1,31),INTERVAL 1 MONTH),DATE_SUB(DATE '2024-02-29',INTERVAL 1 YEAR), DATE_DIFF(DATE '2024-01-01',DATE '2023-12-31',YEAR),DATE_TRUNC(DATE '2021-01-01',ISOYEAR),EXTRACT(ISOWEEK FROM DATE '2021-01-01'), EXTRACT(ISOYEAR FROM DATE '2021-01-01'), LAST_DAY(DATE '2024-02-04'),ARRAY_LENGTH(GENERATE_DATE_ARRAY(DATE '2000-01-01', DATE '2000-01-05'))";
    let date = |s: &str| Date(s.parse().unwrap());
    assert_eq!(
        db.query(q)?.rows,
        [vec![
            date("2024-02-29"),
            date("2023-02-28"),
            Int(1),
            date("2019-12-30"),
            Int(53),
            Int(2020),
            date("2024-02-29"),
            Int(5)
        ]]
    );
    Ok(())
}

#[test]
fn ieee_values_and_grouping() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let nan = ieee(f64::NAN);
    let inf = ieee(f64::INFINITY);
    let neg = ieee(f64::NEG_INFINITY);
    let q = "SELECT IEEE_DIVIDE(1.,0.), IEEE_DIVIDE(-1.,0.), IEEE_DIVIDE(0.,0.), IS_NAN(IEEE_DIVIDE(0.,0.)), IS_INF(IEEE_DIVIDE(5.,0.)), SAFE_DIVIDE(1.,0.)";
    assert_eq!(
        db.query(q)?.rows,
        [vec![
            inf.clone(),
            neg.clone(),
            nan.clone(),
            Bool(true),
            Bool(true),
            Null
        ]]
    );
    let q = "SELECT x=x,x!=x,x<1,x>=1,x BETWEEN -1 AND 1,IS_NAN(x+x),TO_JSON_STRING(x) FROM (SELECT CAST('NaN' AS FLOAT64) x)";
    assert_eq!(
        db.query(q)?.rows,
        [vec![
            Bool(false),
            Bool(true),
            Bool(false),
            Bool(false),
            Bool(false),
            Bool(true),
            Text("\"NaN\"".into())
        ]]
    );
    let q = "SELECT x, COUNT(*) FROM UNNEST([IEEE_DIVIDE(1.,0.),IEEE_DIVIDE(0.,0.),0.,IEEE_DIVIDE(-1.,0.),IEEE_DIVIDE(0.,0.),-0.]) x GROUP BY x ORDER BY x";
    assert_eq!(
        db.query(q)?.rows,
        [
            vec![nan.clone(), Int(2)],
            vec![neg, Int(1)],
            vec![number(0.)?, Int(2)],
            vec![inf, Int(1)]
        ]
    );
    let q = "SELECT MIN(x),MAX(x),SUM(x),AVG(x) FROM UNNEST([1.,IEEE_DIVIDE(0.,0.),2.]) x";
    assert_eq!(db.query(q)?.rows, [vec![nan; 4]]);
    assert!(db.query("SELECT 1e308*1e308").is_err());
    Ok(())
}

#[test]
fn advanced_scalar_roots() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT SQRT(NUMERIC '2'),CBRT(BIGNUMERIC '-8'),CBRT(-27.0),PI(),PI_NUMERIC(),PI_BIGNUMERIC(),SAFE.SQRT(NUMERIC '-1')")?;
    assert_eq!(
        r.rows,
        [vec![
            Value::Numeric("1.414213562".parse()?),
            Value::Numeric(Numeric::parse("-2", true)?),
            number(-3.)?,
            number(std::f64::consts::PI)?,
            Value::Numeric("3.141592654".parse()?),
            Value::Numeric(Numeric::parse(
                "3.14159265358979323846264338327950288420",
                true
            )?),
            Null
        ]]
    );
    let r = db.query("SELECT SEC(0),SECH(0),SAFE.CSC(0),SAFE.CSCH(0),SAFE.COT(0),SAFE.COTH(0)")?;
    assert_eq!(
        r.rows,
        [vec![number(1.)?, number(1.)?, Null, Null, Null, Null]]
    );
    Ok(())
}
#[test]
fn advanced_scalar_lazy_handlers() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT IFERROR(DIV(1,0),7),ISERROR(ERROR('bad')),NULLIFERROR(DIV(1,0)),IFERROR(1,ERROR('unused')),ZEROIFNULL(CAST(NULL AS DOUBLE)),NULLIFZERO(NUMERIC '0')")?;
    assert_eq!(
        r.rows,
        [vec![Int(7), Bool(true), Null, Int(1), number(0.)?, Null]]
    );
    Ok(())
}

#[test]
fn guest_decimal_math() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query("SELECT EXP(NUMERIC '1'), LN(BIGNUMERIC '2'), LOG(NUMERIC '8',NUMERIC '2'), LOG10(NUMERIC '100'), POW(NUMERIC '-2', NUMERIC '-3'), SAFE.LN(NUMERIC '-1')")?;
    assert_eq!(
        r.rows,
        [vec![
            Value::Numeric(Numeric::parse("2.718281828", false)?),
            Value::Numeric(Numeric::parse(
                "0.69314718055994530941723212145817656808",
                true
            )?),
            Value::Numeric(Numeric::parse("3", false)?),
            Value::Numeric(Numeric::parse("2", false)?),
            Value::Numeric(Numeric::parse("-0.125", false)?),
            Null,
        ]]
    );
    Ok(())
}
