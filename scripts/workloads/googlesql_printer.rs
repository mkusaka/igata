//! FORMAT's printf grammar is independent of the date/time directives.
use super::*;
use std::fmt::Write;

const LIMIT: usize = 1 << 20;
const BAD: &str = "invalid FORMAT specification";
fn quoted(bytes: &[u8], binary: bool) -> ResultOf<String> {
    let mut out = String::from(if binary { "b\"" } else { "\"" });
    if binary {
        for &b in bytes {
            match b {
                b'"' | b'\\' => {
                    out.push('\\');
                    out.push(b as char)
                }
                b' '..=b'~' => out.push(b as char),
                b'\t' => out.push_str("\\t"),
                b'\n' => out.push_str("\\n"),
                b'\r' => out.push_str("\\r"),
                _ => write!(&mut out, "\\x{b:02x}").unwrap(),
            }
        }
    } else {
        let s = std::str::from_utf8(bytes).map_err(|_| BAD)?;
        for c in s.chars() {
            match c {
                '"' | '\\' => {
                    out.push('\\');
                    out.push(c)
                }
                '\t' => out.push_str("\\t"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                _ if c.is_control() => write!(&mut out, "\\u{:04x}", c as u32).unwrap(),
                _ => out.push(c),
            }
        }
    }
    out.push('"');
    Ok(out)
}
fn describe(v: &Value, typed: bool) -> ResultOf<String> {
    let tagged = |name: &str, s: String| if typed { format!("{name} \"{s}\"") } else { s };
    Ok(match v {
        Null => "NULL".into(),
        Bool(b) => b.to_string(),
        Int32(n) => n.to_string(),
        Uint32(n) => n.to_string(),
        Uint64(n) => n.to_string(),
        Float32(n) => (n.get() as f32).to_string(),
        Int(n) => n.to_string(),
        Double(d) => {
            let mut s = d.to_string().to_ascii_lowercase();
            if typed && !d.get().is_finite() {
                s = format!("CAST(\"{s}\" AS FLOAT64)")
            } else if d.get().is_finite() && !s.contains(['.', 'e']) {
                s.push_str(".0")
            }
            s
        }
        Proto(inner) | Variant(inner) => describe(inner, typed)?,
        Uuid(id) => tagged("UUID", id.to_string()),
        Geography(s) | Text(s) | Enum { name: s, .. } => {
            if typed {
                quoted(s.as_bytes(), false)?
            } else {
                s.clone()
            }
        }
        Bytes(b) | Message(b) => {
            let s = quoted(b, true)?;
            if typed { s } else { s[2..s.len() - 1].into() }
        }
        Value::Json(j) => {
            if typed {
                format!("JSON {}", quoted(j.to_string().as_bytes(), false)?)
            } else {
                j.to_string()
            }
        }
        Value::Numeric(n) => tagged(
            if n.big() { "BIGNUMERIC" } else { "NUMERIC" },
            n.to_string(),
        ),
        Date(d) => tagged("DATE", d.to_string()),
        DateTime(d) => tagged("DATETIME", d.to_string()),
        Timestamp(d) => tagged("TIMESTAMP", d.to_string()),
        Time(d) => tagged("TIME", d.to_string()),
        Interval(i) => {
            if typed {
                format!("INTERVAL \"{i}\" YEAR TO SECOND")
            } else {
                i.to_string()
            }
        }
        Range(r) => r.to_string(),
        Array(items) | Vector(items) => format!(
            "[{}]",
            items
                .iter()
                .map(|x| describe(x, typed))
                .collect::<ResultOf<Vec<_>>>()?
                .join(", ")
        ),
        Struct(fields) => format!(
            "({})",
            fields
                .iter()
                .map(|(_, v)| describe(v, typed))
                .collect::<ResultOf<Vec<_>>>()?
                .join(", ")
        ),
        Map(items) => format!(
            "MAP{{{}}}",
            items
                .iter()
                .map(|(k, v)| Ok(format!("{}: {}", describe(k, typed)?, describe(v, typed)?)))
                .collect::<ResultOf<Vec<_>>>()?
                .join(", ")
        ),
    })
}

#[derive(Default)]
struct Spec {
    left: bool,
    sign: bool,
    blank: bool,
    alternate: bool,
    zeros: bool,
    groups: bool,
    width: usize,
    precision: Option<usize>,
}
type Input<'a> = std::iter::Peekable<std::str::Chars<'a>>;
type Args<'a> = std::slice::Iter<'a, Value>;
fn amount(fmt: &mut Input<'_>, args: &mut Args<'_>) -> ResultOf<Option<i64>> {
    let n = if fmt.next_if_eq(&'*').is_some() {
        match args.next() {
            Some(Int(n)) => *n,
            Some(Null) => return Ok(None),
            _ => return Err(BAD.into()),
        }
    } else {
        let mut n = 0;
        while let Some(c) = fmt.next_if(|c| c.is_ascii_digit()) {
            n = n * 10 + i64::from(c as u8 - b'0');
            if n > LIMIT as i64 {
                break;
            }
        }
        n
    };
    if n.unsigned_abs() > LIMIT as u64 {
        return Err("FORMAT width limit".into());
    }
    Ok(Some(n))
}
fn fractional(s: &str, n: usize) -> String {
    let (whole, part) = s.split_once('.').unwrap_or((s, ""));
    if n == 0 {
        whole.to_owned()
    } else {
        format!("{whole}.{part:0<n$}")
    }
}
pub(super) fn float(x: f64, c: char, p: usize, alternate: bool) -> String {
    let mut body = if x.is_finite() {
        let general = matches!(c, 'g' | 'G');
        let digits = if general { p.max(1) - 1 } else { p };
        let scientific = format!("{x:.digits$e}");
        let (mantissa, exp) = scientific.split_once('e').unwrap();
        let e = exp.parse::<i32>().unwrap();
        let fixed = matches!(c, 'f' | 'F') || general && (-4..=digits as i32).contains(&e);
        let mut text = if fixed {
            let n = if general {
                (digits as i32 - e) as usize
            } else {
                p
            };
            format!("{x:.n$}")
        } else {
            mantissa.into()
        };
        if alternate && !text.contains('.') {
            text.push('.')
        }
        if general && !alternate && text.contains('.') {
            text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
        }
        if !fixed {
            write!(&mut text, "e{e:+03}").unwrap()
        }
        text
    } else {
        x.to_string().to_ascii_lowercase()
    };
    if c.is_ascii_uppercase() {
        body.make_ascii_uppercase()
    }
    body
}
impl Spec {
    fn render(&self, c: char, v: &Value, db: &Execution<'_>) -> ResultOf<String> {
        if self.precision.is_some_and(|n| n > 16384) {
            return Err("FORMAT precision limit".into());
        }
        let mut prefix = "";
        let mut numeric = true;
        let mut integer = false;
        let mut negative = false;
        let mut body = match (c, v) {
            ('d' | 'i' | 'o' | 'x' | 'X' | 'u', Int(i)) => {
                integer = true;
                negative = *i < 0;
                let n = i.unsigned_abs();
                let mut text = match c {
                    'o' => format!("{n:o}"),
                    'x' => format!("{n:x}"),
                    'X' => format!("{n:X}"),
                    _ => n.to_string(),
                };
                if let Some(p) = self.precision {
                    if p == 0 && n == 0 {
                        text.clear()
                    } else if p > text.len() {
                        text = format!("{text:0>p$}")
                    }
                }
                if self.alternate {
                    prefix = match c {
                        'o' if !text.starts_with('0') => "0",
                        'x' if n != 0 => "0x",
                        'X' if n != 0 => "0X",
                        _ => "",
                    };
                }
                text
            }
            ('f' | 'F' | 'e' | 'E' | 'g' | 'G', Double(d) | Float32(d)) => {
                let x = d.get();
                negative = x.is_sign_negative();
                float(x.abs(), c, self.precision.unwrap_or(6), self.alternate)
            }
            ('f' | 'F', Value::Numeric(n)) => {
                let p = self.precision.unwrap_or(6);
                let rounded = decimal::eval("round", &[v.clone(), Int(p as i64)])?;
                let Value::Numeric(d) = rounded else {
                    return Err(BAD.into());
                };
                let text = d.to_string();
                negative = text.starts_with('-') || n.to_string().starts_with('-');
                let mut body = fractional(text.trim_start_matches('-'), p);
                if p == 0 && self.alternate {
                    body.push('.')
                }
                body
            }
            ('g' | 'G' | 'e' | 'E', Value::Numeric(n)) => {
                let x = n.to_string().parse::<f64>().map_err(|_| BAD)?;
                negative = x.is_sign_negative();
                float(x.abs(), c, self.precision.unwrap_or(6), self.alternate)
            }
            ('s', Text(s)) => {
                numeric = false;
                s.clone()
            }
            ('p' | 'P', Value::Json(_)) => {
                numeric = false;
                let Text(s) = document::eval("to_json_string", &[v.clone(), Bool(c == 'P')], db)?
                else {
                    return Err(BAD.into());
                };
                s
            }
            ('t' | 'T', _) => {
                numeric = false;
                describe(v, c == 'T')?
            }
            _ => return Err(BAD.into()),
        };
        if !numeric
            && let Some(p) = self.precision
            && let Some((i, _)) = body.char_indices().nth(p)
        {
            body.truncate(i)
        }
        if numeric && self.groups {
            let (k, sep) = match c {
                'x' | 'X' => (4, ':'),
                'o' => (4, ' '),
                _ => (3, ','),
            };
            let end = if integer {
                body.len()
            } else {
                body.find(['.', 'e', 'E']).unwrap_or(body.len())
            };
            let mut grouped = String::with_capacity(body.len() + end / k);
            for (i, ch) in body.chars().enumerate() {
                if i != 0 && i < end && (end - i).is_multiple_of(k) {
                    grouped.push(sep)
                }
                grouped.push(ch)
            }
            body = grouped;
        }
        let sign = if negative {
            "-"
        } else if !numeric {
            ""
        } else if self.sign {
            "+"
        } else if self.blank {
            " "
        } else {
            ""
        };
        let pad = self
            .width
            .saturating_sub(sign.len() + prefix.len() + body.chars().count());
        Ok(if self.left {
            format!("{sign}{prefix}{body}{}", " ".repeat(pad))
        } else if self.zeros && numeric && !(integer && self.precision.is_some()) {
            format!("{sign}{prefix}{}{body}", "0".repeat(pad))
        } else {
            format!("{}{sign}{prefix}{body}", " ".repeat(pad))
        })
    }
}
pub(super) fn eval(input: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    let [Text(fmt), args @ ..] = input else {
        return if input.first() == Some(&Null) {
            Ok(Null)
        } else {
            Err(BAD.into())
        };
    };
    let mut args = args.iter();
    let mut chars = fmt.chars().peekable();
    let mut out = String::new();
    db.work(fmt.len())?;
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        if chars.next_if_eq(&'%').is_some() {
            out.push('%');
            continue;
        }
        let mut spec = Spec::default();
        while let Some(f) = chars.next_if(|c| "-+ #0'".contains(*c)) {
            match f {
                '-' => spec.left = true,
                '+' => spec.sign = true,
                ' ' => spec.blank = true,
                '#' => spec.alternate = true,
                '0' => spec.zeros = true,
                _ => spec.groups = true,
            }
        }
        let Some(width) = amount(&mut chars, &mut args)? else {
            return Ok(Null);
        };
        spec.left |= width < 0;
        spec.width = width.unsigned_abs() as usize;
        if chars.next_if_eq(&'.').is_some() {
            let Some(p) = amount(&mut chars, &mut args)? else {
                return Ok(Null);
            };
            spec.precision = usize::try_from(p).ok();
        }
        let c = chars.next().ok_or(BAD)?;
        let v = args.next().ok_or(BAD)?;
        if *v == Null && !matches!(c, 't' | 'T') {
            return Ok(Null);
        }
        let part = spec.render(c, v, db)?;
        db.bytes(part.len())?;
        out.push_str(&part);
        if out.len() > LIMIT {
            return Err("FORMAT result limit".into());
        }
    }
    if args.next().is_some() {
        return Err(BAD.into());
    }
    Ok(Text(out))
}
#[test]
fn printer_width_sign_precision() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query(r#"SELECT FORMAT("%+05d %#x %'d %.2f %.2e %.4g %%",3,42,12345,1.25,2.0,0.125), FORMAT('%*.*s',5,2,'日本語'), FORMAT('%t %T',NULL,'abc')"#)?;
    assert_eq!(
        r.rows,
        [vec![
            Text("+0003 0x2a 12,345 1.25 2.00e+00 0.125 %".into()),
            Text("   日本".into()),
            Text("NULL \"abc\"".into())
        ]]
    );
    Ok(())
}
#[test]
fn printer_formats_float_columns() -> ResultOf<()> {
    let mut db = Database::new(vec![Table {
        name: "float_values".into(),
        columns: vec![("id".into(), Type::Int64), ("f".into(), Type::Float32)],
        rows: vec![
            vec![Int(0), widths::float(0.25)],
            vec![Int(1), widths::float(1_000_000.0)],
            vec![Int(2), Null],
        ],
    }])?;
    let result = db.query(
        "SELECT FORMAT('%g', f), FORMAT('%+.2f', f), FORMAT('%.2E', f)
         FROM float_values ORDER BY id",
    )?;
    assert_eq!(
        result.rows,
        [
            vec![
                Text("0.25".into()),
                Text("+0.25".into()),
                Text("2.50E-01".into()),
            ],
            vec![
                Text("1e+06".into()),
                Text("+1000000.00".into()),
                Text("1.00E+06".into()),
            ],
            vec![Null; 3],
        ],
    );
    Ok(())
}

#[test]
fn printer_decimal_compound_and_errors() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query(r#"SELECT FORMAT('%.2f', NUMERIC '12345678901234567890.125'), FORMAT('%t',[1,2,3]),FORMAT('%p',JSON '{"n":1}'), FORMAT('%d',CAST(NULL AS INT64))"#)?;
    assert_eq!(
        r.rows,
        [vec![
            Text("12345678901234567890.13".into()),
            Text("[1, 2, 3]".into()),
            Text("{\"n\":1}".into()),
            Null
        ]]
    );
    for sql in [
        "SELECT FORMAT('%d','bad')",
        "SELECT FORMAT('%s')",
        "SELECT FORMAT('%*s',10000000,'x')",
    ] {
        assert!(db.query(sql).is_err())
    }
    Ok(())
}
