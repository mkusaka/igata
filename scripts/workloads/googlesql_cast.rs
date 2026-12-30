//! CAST models and time-zone expressions from the resolved AST.
use super::*;
const BAD: &str = "invalid SQL cast format";

pub(super) fn convert(
    v: Value,
    ty: Type,
    format: Option<Value>,
    zone: Option<Value>,
    db: &Execution<'_>,
) -> ResultOf<Value> {
    if v == Null || format == Some(Null) || zone == Some(Null) {
        return Ok(Null);
    }
    let Some(Text(model)) = format else {
        let name = match ty {
            Type::Timestamp => "timestamp",
            Type::Date => "date",
            Type::DateTime => "datetime",
            Type::Time => "time",
            Type::String => {
                return temporal::eval(
                    "format_timestamp",
                    &[Text("%F %H:%M:%E*S%Ez".into()), v, zone.ok_or(BAD)?],
                    db,
                );
            }
            _ => return Err(BAD.into()),
        };
        return temporal::eval(name, &[v, zone.ok_or(BAD)?], db);
    };
    if model.len() > 65536 {
        return Err(BAD.into());
    }
    db.work(model.len())?;
    if ty == Type::Bytes || matches!(v, Bytes(_)) {
        return bytes(v, &model.to_ascii_uppercase(), db);
    }
    if ty == Type::String && !matches!(&v, Date(_) | DateTime(_) | Time(_) | Timestamp(_)) {
        return numeric(v, &model, db);
    }
    let name = match ty {
        Type::Timestamp => "parse_timestamp",
        Type::Date => "parse_date",
        Type::DateTime => "parse_datetime",
        Type::Time => "parse_time",
        Type::String => match &v {
            Date(_) => "format_date",
            DateTime(_) => "format_datetime",
            Time(_) => "format_time",
            Timestamp(_) => "format_timestamp",
            _ => return Err(BAD.into()),
        },
        _ => return Err(BAD.into()),
    };
    let fmt = translate(&model)?;
    let mut args = vec![Text(fmt), v];
    args.extend(zone);
    temporal::eval(name, &args, db)
}

fn bytes(v: Value, model: &str, db: &Execution<'_>) -> ResultOf<Value> {
    let reverse = matches!(v, Text(_));
    match model {
        "HEX" | "BASE16" | "BASE32" | "BASE64" | "BASE64M" => {
            let name = match (model, reverse) {
                ("HEX" | "BASE16", true) => "from_hex",
                ("HEX" | "BASE16", false) => "to_hex",
                ("BASE32", true) => "from_base32",
                ("BASE32", false) => "to_base32",
                (_, true) => "from_base64",
                _ => "to_base64",
            };
            let v = match v {
                Text(mut s) if name == "from_base64" => {
                    s.retain(|c| !c.is_ascii_whitespace());
                    Text(s)
                }
                other => other,
            };
            let result = binary::eval(name, &[v], db)?;
            if model == "BASE64M"
                && let Text(ref s) = result
            {
                return Ok(Text(
                    s.as_bytes()
                        .chunks(76)
                        .map(|b| String::from_utf8_lossy(b))
                        .collect::<Vec<_>>()
                        .join("\n"),
                ));
            }
            Ok(result)
        }
        "ASCII" | "UTF8" | "UTF-8" => match v {
            Text(s) if model != "ASCII" || s.is_ascii() => Ok(Bytes(s.into_bytes())),
            Bytes(b) if model != "ASCII" || b.is_ascii() => cast(Bytes(b), Type::String),
            _ => Err(BAD.into()),
        },
        "BASE2" | "BASE8" => {
            let (width, radix) = if model == "BASE2" { (8, 2) } else { (3, 8) };
            match v {
                Bytes(b) => Ok(Text(
                    b.into_iter()
                        .map(|x| {
                            if radix == 2 {
                                format!("{x:08b}")
                            } else {
                                format!("{x:03o}")
                            }
                        })
                        .collect(),
                )),
                Text(s) if s.is_ascii() && s.bytes().all(|b| b.is_ascii_digit()) => {
                    let mut out = Vec::new();
                    for part in s.as_bytes().rchunks(width) {
                        out.push(
                            u8::from_str_radix(std::str::from_utf8(part).map_err(|_| BAD)?, radix)
                                .map_err(|_| BAD)?,
                        )
                    }
                    out.reverse();
                    Ok(Bytes(out))
                }
                _ => Err(BAD.into()),
            }
        }
        _ => Err(BAD.into()),
    }
}
fn translate(model: &str) -> ResultOf<String> {
    const FIELDS: &[(&str, &str)] = &[
        ("TZH:TZM", "%Ez"),
        ("TZHTZM", "%z"),
        ("YYYY", "%Y"),
        ("RRRR", "%Y"),
        ("IYYY", "%G"),
        ("IY", "%g"),
        ("IW", "%V"),
        ("YY", "%y"),
        ("RR", "%y"),
        ("MONTH", "%B"),
        ("MON", "%b"),
        ("MM", "%m"),
        ("MI", "%M"),
        ("DDD", "%j"),
        ("DD", "%d"),
        ("DAY", "%A"),
        ("DY", "%a"),
        ("HH24", "%H"),
        ("HH12", "%I"),
        ("HH", "%I"),
        ("SS", "%S"),
        ("AM", "%p"),
        ("PM", "%p"),
        ("Q", "%Q"),
    ];
    let upper = model.to_ascii_uppercase();
    let mut out = String::new();
    let mut s = upper.as_str();
    while !s.is_empty() {
        if let Some(end) = s.strip_prefix('"') {
            let n = end.find('"').ok_or(BAD)?;
            let start = model.len() - end.len();
            out.push_str(&model[start..start + n].replace('%', "%%"));
            s = &end[n + 1..];
        } else if let Some(t) = s.strip_prefix("SS.FF") {
            let n = t.as_bytes().first().copied().ok_or(BAD)?;
            if !(b'1'..=b'6').contains(&n) {
                return Err(BAD.into());
            }
            out.push_str(&format!("%E{}S", char::from(n)));
            s = &t[1..];
        } else if let Some((item, fmt)) = FIELDS.iter().find(|(item, _)| s.starts_with(item)) {
            out.push_str(fmt);
            s = &s[item.len()..];
        } else {
            let c = s.chars().next().ok_or(BAD)?;
            if c.is_alphanumeric() {
                return Err(BAD.into());
            }
            if c == '%' {
                out.push('%')
            }
            out.push(c);
            s = &s[c.len_utf8()..];
        }
    }
    Ok(out)
}

fn numeric(v: Value, model: &str, db: &Execution<'_>) -> ResultOf<Value> {
    let upper = model.to_ascii_uppercase();
    let fill = upper.contains("FM");
    let spec = upper.replace("FM", "").replace('G', ",").replace('D', ".");
    let (spec, mode) = if let Some(s) = spec.strip_suffix("MI") {
        (s, "MI")
    } else if let Some(s) = spec.strip_suffix("PR") {
        (s, "PR")
    } else if let Some(s) = spec.strip_suffix('S') {
        (s, "end")
    } else if let Some(s) = spec.strip_prefix('S') {
        (s, "start")
    } else {
        (spec.as_str(), "")
    };
    let currency = spec.contains('$');
    let spec = spec.replace('$', "");
    let scientific = spec.ends_with("EEEE");
    let base = spec.strip_suffix("EEEE").unwrap_or(&spec);
    let (whole, frac) = base.split_once('.').unwrap_or((base, ""));
    if !whole.bytes().all(|b| matches!(b, b'9' | b'0' | b','))
        || !frac.bytes().all(|b| matches!(b, b'9' | b'0'))
        || whole.is_empty() && frac.is_empty()
    {
        return Err(BAD.into());
    }
    let number = match v {
        Float32(f) => Double(f),
        Double(_) | Value::Numeric(_) => v,
        _ => cast(cast(v, Type::String)?, Type::BigNumeric)?,
    };
    let c = if scientific {
        if model.contains('e') { 'e' } else { 'E' }
    } else {
        'f'
    };
    let Text(value) = printer::eval(&[Text(format!("%.{}{c}", frac.len())), number], db)? else {
        return Err(BAD.into());
    };
    let negative = value.starts_with('-');
    let value = value.trim_start_matches('-');
    let (value, exponent) = value.split_at(value.find(['e', 'E']).unwrap_or(value.len()));
    let (word, tail) = value.split_once('.').unwrap_or((value, ""));
    let mut digits = if word == "0" && !frac.is_empty() {
        ""
    } else {
        word
    }
    .chars()
    .rev();
    let mut out = Vec::new();
    let mandatory = whole.find('0').unwrap_or(whole.len());
    for (i, b) in whole.bytes().enumerate().rev() {
        let c = if b == b',' {
            if digits.clone().next().is_some() || i > mandatory {
                ','
            } else {
                ' '
            }
        } else {
            digits
                .next()
                .unwrap_or(if i >= mandatory { '0' } else { ' ' })
        };
        out.push(c)
    }
    let overflow = digits.next().is_some();
    let mut body: String = out.into_iter().rev().collect();
    if base.contains('.') {
        body.push('.');
        body.push_str(tail)
    }
    if overflow {
        body = body
            .chars()
            .map(|c| if c == '.' || c == ',' { c } else { '#' })
            .collect()
    }
    if fill {
        body = body.trim_start().into();
        if !overflow {
            for c in frac.chars().rev() {
                if c != '9' || !body.ends_with('0') {
                    break;
                }
                body.pop();
            }
        }
    }
    body.push_str(exponent);
    let sign = if negative {
        "-"
    } else if mode == "end" || mode == "start" {
        "+"
    } else if fill {
        ""
    } else {
        " "
    };
    let blank = if fill { "" } else { " " };
    let (left, right) = match mode {
        "PR" if negative => ("<", ">"),
        "PR" => (blank, blank),
        "MI" | "end" => ("", sign),
        _ => (sign, ""),
    };
    let padding = body.len() - body.trim_start().len();
    let currency = if currency { "$" } else { "" };
    Ok(Text(format!(
        "{}{left}{currency}{}{right}",
        &body[..padding],
        &body[padding..]
    )))
}

#[test]
fn cast_enum_descriptors_and_composite_types() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT CAST('ROUND_HALF_EVEN' AS ROUNDING_MODE),CAST(2 AS BITWISE_AGG_MODE),CAST('FIRST' AS ARRAY_FIND_MODE),CAST('BIG' AS ENDIANNESS),SAFE_CAST('bad' AS ARRAY_ZIP_MODE)")?;
    let label = |number, name: &str| Enum {
        number,
        name: name.into(),
    };
    assert_eq!(
        r.rows,
        [vec![
            label(2, "ROUND_HALF_EVEN"),
            label(2, "PAD"),
            label(1, "FIRST"),
            label(1, "BIG"),
            Null
        ]]
    );
    let r=db.query("SELECT CAST(a AS ARRAY<STRING>),CAST(s AS STRUCT<x STRING,y INT64>),n::STRING FROM (SELECT [1,2] a,STRUCT(1 AS a,'2' AS b) s, 3 AS n)")?;
    assert_eq!(
        r.rows,
        [vec![
            Array(vec![Text("1".into()), Text("2".into())]),
            Struct(vec![("x".into(), Text("1".into())), ("y".into(), Int(2))]),
            Text("3".into())
        ]]
    );
    Ok(())
}
#[test]
fn cast_sql_format_models() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT CAST(b'ABC' AS STRING FORMAT 'HEX'),CAST('QQ==' AS BYTES FORMAT 'BASE64'),CAST(b'AB' AS STRING FORMAT 'BASE2'),SAFE_CAST('zz' AS BYTES FORMAT 'HEX')")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("414243".into()),
            Bytes(vec![65]),
            Text("0100000101000010".into()),
            Null
        ]]
    );
    let r=db.query("SELECT CAST('2025-01-02' AS DATE FORMAT 'YYYY-MM-DD'),CAST(TIMESTAMP '2020-06-01 11:30:00+00' AS STRING FORMAT 'YYYY-MM-DD HH24:MI:SS TZH:TZM' AT TIME ZONE 'UTC')")?;
    assert_eq!(
        r.rows,
        [vec![
            Date("2025-01-02".parse()?),
            Text("2020-06-01 11:30:00 +00:00".into())
        ]]
    );
    let r=db.query("SELECT CAST(1234 AS STRING FORMAT '9999'),CAST(NUMERIC '-9857.125' AS STRING FORMAT 'FM9,999.00')")?;
    assert_eq!(
        r.rows,
        [vec![Text(" 1234".into()), Text("-9,857.13".into())]]
    );
    Ok(())
}
