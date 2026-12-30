//! A typed TSV frontend. Guest code never receives a host path.
use igata_googlesql::{
    Database, Json, Numeric, Parameter, ResultSet, Table, Type, Value, base64, from_base64,
};
use std::{
    env, fs,
    io::{self, Read, Write},
    process::ExitCode,
};
const USAGE: &str = "igata-googlesql [--table NAME=FILE.tsv]... [--proto-file FILE.pb]... [--param [NAME:]TYPE=VALUE]... [--execute STATEMENT]... [[--expr | --script] SQL]\nHeader: column:TYPE (INT64, DOUBLE, NUMERIC, BIGNUMERIC, DATE, TIME, DATETIME, TIMESTAMP, INTERVAL, RANGE<DATE>, RANGE<DATETIME>, RANGE<TIMESTAMP>, BOOL, STRING, JSON, BYTES (base64) or ARRAY<T>), separated by tabs. NULL is \\N.";

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}
fn unescape(s: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        out.push(if c != '\\' {
            c
        } else {
            match chars.next() {
                Some('t') => '\t',
                Some('r') => '\r',
                Some('n') => '\n',
                Some('\\') => '\\',
                _ => return Err("invalid TSV escape".into()),
            }
        });
    }
    Ok(out)
}

fn kind(ty: &str) -> Result<Type, String> {
    Ok(match ty.to_ascii_uppercase().as_str() {
        "INT32" => Type::Int32,
        "UINT32" => Type::Uint32,
        "UINT64" => Type::Uint64,
        "FLOAT" | "FLOAT32" => Type::Float32,
        "ARRAY<INT32>" => Type::Array(&Type::Int32),
        "ARRAY<UINT32>" => Type::Array(&Type::Uint32),
        "ARRAY<UINT64>" => Type::Array(&Type::Uint64),
        "ARRAY<FLOAT>" | "ARRAY<FLOAT32>" => Type::Array(&Type::Float32),
        "INT64" => Type::Int64,
        "DOUBLE" => Type::Double,
        "TIME" => Type::Time,
        "DATETIME" => Type::DateTime,
        "TIMESTAMP" => Type::Timestamp,
        "INTERVAL" => Type::Interval,
        "ARRAY<INTERVAL>" => Type::Array(&Type::Interval),
        "RANGE<DATE>" => Type::Range(&Type::Date),
        "RANGE<DATETIME>" => Type::Range(&Type::DateTime),
        "RANGE<TIMESTAMP>" => Type::Range(&Type::Timestamp),
        "ARRAY<RANGE<DATE>>" => Type::Array(&Type::Range(&Type::Date)),
        "ARRAY<RANGE<DATETIME>>" => Type::Array(&Type::Range(&Type::DateTime)),
        "ARRAY<RANGE<TIMESTAMP>>" => Type::Array(&Type::Range(&Type::Timestamp)),
        "ARRAY<TIME>" => Type::Array(&Type::Time),
        "ARRAY<DATETIME>" => Type::Array(&Type::DateTime),
        "ARRAY<TIMESTAMP>" => Type::Array(&Type::Timestamp),
        "DATE" => Type::Date,
        "BOOL" => Type::Bool,
        "ARRAY<JSON>" => Type::Array(&Type::Json),
        "GEOGRAPHY" => Type::Geography,
        "JSON" => Type::Json,
        "VECTOR" => Type::Vector,
        "VARIANT" => Type::Variant,
        "NUMERIC" => Type::Numeric,
        "BIGNUMERIC" => Type::BigNumeric,
        "ARRAY<NUMERIC>" => Type::Array(&Type::Numeric),
        "ARRAY<BIGNUMERIC>" => Type::Array(&Type::BigNumeric),
        "UUID" => Type::Uuid,
        "ARRAY<UUID>" => Type::Array(&Type::Uuid),
        "BYTES" => Type::Bytes,
        "ARRAY<BYTES>" => Type::Array(&Type::Bytes),
        "STRING" => Type::String,
        "ARRAY<STRING>" => Type::Array(&Type::String),
        "ARRAY<INT64>" => Type::Array(&Type::Int64),
        "ARRAY<DOUBLE>" => Type::Array(&Type::Double),
        "ARRAY<DATE>" => Type::Array(&Type::Date),
        "ARRAY<BOOL>" => Type::Array(&Type::Bool),
        _ => return Err(format!("unsupported type {ty}")),
    })
}

fn value(ty: Type, s: &str) -> Result<Value, String> {
    if s == r"\N" {
        return Ok(Value::Null);
    }
    let invalid = || format!("invalid {ty:?} value");
    Ok(match ty {
        Type::Double => Value::Double(s.parse().map_err(|_| invalid())?),
        Type::Time => Value::Time(s.parse()?),
        Type::Timestamp => Value::Timestamp(s.parse()?),
        Type::Interval => Value::Interval(s.parse()?),
        Type::Range(t) => Value::Range(Box::new(igata_googlesql::SqlRange::parse(s, *t)?)),
        Type::Message(_) | Type::Enum(_) => {
            return Err("protocol inputs require a registered descriptor".into());
        }
        Type::Map(..) => return Err("MAP inputs require the Rust API".into()),
        Type::DateTime => Value::DateTime(s.parse()?),
        Type::Date => Value::Date(s.parse().map_err(|_| invalid())?),
        Type::Int32 => Value::Int32(s.parse().map_err(|_| invalid())?),
        Type::Uint32 => Value::Uint32(s.parse().map_err(|_| invalid())?),
        Type::Uint64 => Value::Uint64(s.parse().map_err(|_| invalid())?),
        Type::Float32 => Value::Float32(igata_googlesql::Float64::new(
            s.parse::<f32>().map_err(|_| invalid())? as f64,
        )?),
        Type::Int64 => Value::Int(s.parse().map_err(|_| invalid())?),
        Type::Bool => Value::Bool(s.to_ascii_lowercase().parse().map_err(|_| invalid())?),
        Type::Numeric | Type::BigNumeric => {
            Value::Numeric(Numeric::parse(s, ty == Type::BigNumeric)?)
        }
        Type::Geography => Value::Geography(unescape(s)?),
        Type::Json => Value::Json(unescape(s)?.parse()?),
        Type::Uuid => Value::Uuid(s.parse()?),
        Type::Bytes => Value::Bytes(from_base64(s)?),
        Type::String => Value::Text(unescape(s)?),
        Type::Struct(_) => return Err("STRUCT inputs require the Rust API".into()),
        Type::Array(Type::Json) => Value::Array(
            s.parse::<Json>()?
                .into_array()?
                .into_iter()
                .map(Value::Json)
                .collect(),
        ),
        Type::Variant => Value::Variant(Box::new(Value::Json(unescape(s)?.parse()?))),
        Type::Vector => match array(Type::Float32, s)? {
            Value::Array(items) => Value::Vector(items),
            _ => return Err("invalid VECTOR".into()),
        },
        Type::Array(element) => array(*element, s)?,
    })
}

// Each array occupies one TSV field. The element type is declared in the
// header. Only JSON arrays of scalar values are accepted.
fn quoted(input: &mut &str) -> Result<String, String> {
    let mut chars = input
        .strip_prefix('"')
        .ok_or("expected quoted string")?
        .chars();
    let mut units = vec![];
    while let Some(c) = chars.next() {
        let c = match c {
            '"' => {
                *input = chars.as_str();
                return String::from_utf16(&units).map_err(|_| "invalid surrogate".into());
            }
            '\\' => match chars.next() {
                Some(c @ ('"' | '\\' | '/')) => c,
                Some('t') => '\t',
                Some('r') => '\r',
                Some('n') => '\n',
                Some('b') => '\x08',
                Some('f') => '\x0c',
                Some('u') => {
                    let mut n = 0;
                    for _ in 0..4 {
                        n = n * 16
                            + chars
                                .next()
                                .and_then(|c| c.to_digit(16))
                                .ok_or("invalid Unicode escape")?;
                    }
                    units.push(n as u16);
                    continue;
                }
                _ => return Err("invalid string escape".into()),
            },
            c if c < ' ' => return Err("control character in JSON".into()),
            c => c,
        };
        units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
    }
    Err("unterminated JSON string".into())
}
fn json_number(s: &str) -> bool {
    let (n, expo) = s
        .split_once(['e', 'E'])
        .map_or((s, None), |(n, e)| (n, Some(e)));
    let (integer, fraction) = n
        .strip_prefix('-')
        .unwrap_or(n)
        .split_once('.')
        .map_or((n.strip_prefix('-').unwrap_or(n), None), |(n, f)| {
            (n, Some(f))
        });
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    digits(integer)
        && (!integer.starts_with('0') || integer.len() == 1)
        && fraction.is_none_or(digits)
        && expo.is_none_or(|e| digits(e.strip_prefix(['+', '-']).unwrap_or(e)))
}
fn array(element: Type, s: &str) -> Result<Value, String> {
    let mut rest = s
        .trim()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or("expected JSON array")?
        .trim();
    let mut items = vec![];
    while !rest.is_empty() {
        let item = if rest.starts_with('"') {
            let text = quoted(&mut rest)?;
            match element {
                Type::Uuid => Value::Uuid(text.parse()?),
                Type::Bytes => Value::Bytes(from_base64(&text)?),
                Type::String => Value::Text(text),
                Type::Time | Type::DateTime | Type::Timestamp | Type::Interval | Type::Range(_) => {
                    value(element, &text)?
                }
                Type::Date => Value::Date(text.parse()?),
                _ => return Err("unexpected string in array".into()),
            }
        } else {
            let (token, tail) = rest.split_at(rest.find(',').unwrap_or(rest.len()));
            rest = tail;
            let token = token.trim();
            match (token, element) {
                ("null", _) => Value::Null,
                ("true" | "false", Type::Bool) => value(element, token)?,
                (
                    _,
                    Type::Numeric
                    | Type::BigNumeric
                    | Type::Double
                    | Type::Int64
                    | Type::Int32
                    | Type::Uint32
                    | Type::Uint64
                    | Type::Float32,
                ) if json_number(token) => value(element, token)?,
                _ => return Err("invalid JSON element".into()),
            }
        };
        if items.len() >= 1_000_000 {
            return Err("array input exceeds the element limit".into());
        }
        items.push(item);
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        rest = rest.strip_prefix(',').ok_or("missing comma")?.trim_start();
        if rest.is_empty() {
            return Err("trailing comma".into());
        }
    }
    Ok(Value::Array(items))
}

fn json(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Int32(i) => i.to_string(),
        Value::Uint32(i) => i.to_string(),
        Value::Uint64(i) => i.to_string(),
        Value::Float32(f) => json(&Value::Double(*f)),
        Value::Int(i) => i.to_string(),
        Value::Enum { name, .. } => json(&Value::Text(name.clone())),
        Value::Double(n) => n
            .special()
            .map_or_else(|| n.to_string(), |s| format!("\"{s}\"")),
        Value::Geography(wkt) => wkt.clone(),
        Value::Json(j) => j.to_string(),
        Value::Variant(inner) => json(inner),
        Value::Numeric(n) => n.to_string(),
        Value::Proto(inner) => json(inner),
        Value::Uuid(id) => json(&Value::Text(id.to_string())),
        Value::Bytes(b) | Value::Message(b) => json(&Value::Text(base64(b))),
        Value::Time(t) => format!("\"{t}\""),
        Value::DateTime(t) => format!("\"{t}\""),
        Value::Interval(t) => format!("\"{t}\""),
        Value::Range(r) => format!(
            "{{\"start\":{},\"end\":{}}}",
            json(r.start()),
            json(r.end())
        ),
        Value::Map(entries) => format!(
            "[{}]",
            entries
                .iter()
                .map(|(k, v)| format!("{{\"key\":{},\"value\":{}}}", json(k), json(v)))
                .collect::<Vec<_>>()
                .join(",")
        ),
        Value::Timestamp(t) => format!("\"{t}\""),
        Value::Date(d) => format!("\"{d}\""),
        Value::Struct(fields) => format!(
            "{{{}}}",
            fields
                .iter()
                .map(|(n, v)| format!("{}:{}", json(&Value::Text(n.clone())), json(v)))
                .collect::<Vec<_>>()
                .join(",")
        ),
        Value::Array(items) | Value::Vector(items) => {
            format!("[{}]", items.iter().map(json).collect::<Vec<_>>().join(","))
        }
        Value::Text(s) => {
            use std::fmt::Write;
            let mut out = String::from("\"");
            for c in s.chars() {
                match c {
                    '"' | '\\' => {
                        out.push('\\');
                        out.push(c)
                    }
                    c if c < ' ' => write!(out, "\\u{:04x}", c as u32).unwrap(),
                    _ => out.push(c),
                }
            }
            out.push('"');
            out
        }
    }
}

fn parameter(spec: &str) -> Result<Parameter, String> {
    let (decl, s) = spec.split_once('=').ok_or(USAGE)?;
    if let Some((name, ty)) = decl.split_once(':') {
        if name.is_empty() {
            return Err("missing parameter name".into());
        }
        let ty = kind(ty)?;
        Ok(Parameter::named(name, ty, value(ty, s)?))
    } else {
        let ty = kind(decl)?;
        Ok(Parameter::positional(ty, value(ty, s)?))
    }
}

fn table(name: &str, tsv: &str) -> Result<Table, String> {
    let mut lines = tsv.lines();
    let mut columns = vec![];
    for header in lines.next().ok_or("missing table header")?.split('\t') {
        let (col, ty) = header.rsplit_once(':').ok_or("expected name:TYPE")?;
        let ty = kind(ty)?;
        columns.push((unescape(col)?, ty));
    }
    let mut rows = vec![];
    for (i, line) in lines.enumerate() {
        if (i + 1).saturating_mul(columns.len()) > 1_000_000 {
            return Err("TSV table exceeds the field limit".into());
        }
        let mut row = vec![];
        for (j, s) in line.split('\t').enumerate() {
            let (col, ty) = columns.get(j).ok_or("too many TSV fields")?;
            row.push(
                value(*ty, s)
                    .map_err(|_| format!("invalid {ty:?} in {name}.{col} at line {}", i + 2))?,
            );
        }
        if row.len() != columns.len() {
            return Err(format!("wrong field count at line {}", i + 2));
        }
        rows.push(row);
    }
    Ok(Table {
        name: name.into(),
        columns,
        rows,
    })
}

fn run() -> Result<(), String> {
    let mut args = env::args_os()
        .skip(1)
        .map(|s| s.into_string().map_err(|_| "expected UTF-8 arguments"))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter();
    let mut params = vec![];
    let mut writes = vec![];
    let mut expression = false;
    let mut script = false;
    let mut tables = vec![];
    let mut descriptors = vec![];
    let mut descriptor_bytes = 1_u64 << 20;
    let mut remaining = 32 << 20;
    let sql = loop {
        let Some(arg) = args.next() else {
            if writes.is_empty() || !params.is_empty() {
                return Err(USAGE.into());
            }
            break None;
        };
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--execute" => writes.push((args.next().ok_or(USAGE)?, std::mem::take(&mut params))),
            "--param" => params.push(parameter(&args.next().ok_or(USAGE)?)?),
            "--script" => {
                script = true;
                break Some(args.next().ok_or(USAGE)?);
            }
            "--expr" => {
                expression = true;
                break Some(args.next().ok_or(USAGE)?);
            }
            "--" => break Some(args.next().ok_or(USAGE)?),
            "--proto-file" => {
                let path = args.next().ok_or(USAGE)?;
                let mut bytes = Vec::new();
                let n = fs::File::open(path)
                    .and_then(|f| f.take(descriptor_bytes + 1).read_to_end(&mut bytes))
                    .map_err(|_| "cannot read protocol descriptor")? as u64;
                descriptor_bytes = descriptor_bytes
                    .checked_sub(n)
                    .ok_or("protocol descriptor budget exceeded")?;
                if descriptors.len() >= 256 || n == 0 {
                    return Err("invalid protocol descriptor input".into());
                }
                descriptors.push(bytes);
            }
            "--table" => {
                let spec = args.next().ok_or(USAGE)?;
                let (name, path) = spec.split_once('=').ok_or(USAGE)?;
                let mut contents = String::new();
                let n = fs::File::open(path)
                    .and_then(|file| file.take(remaining + 1).read_to_string(&mut contents))
                    .map_err(|e| format!("cannot read table {name}: {e}"))?
                    as u64;
                remaining = remaining.checked_sub(n).ok_or("TSV input exceeds 32 MiB")?;
                tables.push(table(name, &contents)?);
            }
            s if s.starts_with("--") => return Err(USAGE.into()),
            _ => break Some(arg),
        }
    };
    if args.next().is_some() {
        return Err(USAGE.into());
    }
    let mut db = Database::new(tables)?;
    if !descriptors.is_empty() {
        db.register_proto_files(descriptors.iter().map(Vec::as_slice))?;
    }
    // The CLI owns a private in-memory catalog. Nothing is printed or
    // written back to the input files until all statements succeed.
    let mut affected = 0;
    let mut returned = None;
    for (statement, bindings) in writes {
        (affected, returned) = db.execute_returning_with(&statement, &bindings)?;
    }
    let result = match sql {
        Some(sql) if script => db.script_with(&sql, &params)?,
        Some(sql) if expression => ResultSet {
            columns: vec!["value".into()],
            rows: vec![vec![db.evaluate(&sql, &params)?]],
        },
        Some(sql) => db.query_with(&sql, &params)?,
        None => returned.unwrap_or_else(|| ResultSet {
            columns: vec!["affected_rows".into()],
            rows: vec![vec![Value::Int(affected as i64)]],
        }),
    };
    let mut output = io::BufWriter::new(io::stdout().lock());
    let mut line =
        |fields: Vec<String>| writeln!(output, "{}", fields.join("\t")).map_err(|e| e.to_string());
    line(result.columns.iter().map(|s| escape(s)).collect())?;
    for row in result.rows {
        line(
            row.into_iter()
                .map(|v| match v {
                    Value::Null => r"\N".into(),
                    Value::Bool(b) => b.to_string(),
                    Value::Int32(i) => i.to_string(),
                    Value::Uint32(i) => i.to_string(),
                    Value::Uint64(i) => i.to_string(),
                    Value::Float32(i) => (i.get() as f32).to_string(),
                    Value::Int(i) => i.to_string(),
                    Value::Enum { name, .. } => escape(&name),
                    Value::Double(n) => n.to_string(),
                    Value::Geography(wkt) => escape(&wkt),
                    Value::Json(j) => escape(&j.to_string()),
                    Value::Numeric(n) => n.to_string(),
                    Value::Proto(inner) => json(&inner),
                    Value::Uuid(id) => id.to_string(),
                    Value::Bytes(b) | Value::Message(b) => base64(&b),
                    Value::Time(t) => t.to_string(),
                    Value::DateTime(t) => t.to_string(),
                    Value::Timestamp(t) => t.to_string(),
                    Value::Interval(t) => t.to_string(),
                    Value::Range(r) => r.to_string(),
                    Value::Date(d) => d.to_string(),
                    Value::Text(s) => escape(&s),
                    Value::Variant(_)
                    | Value::Vector(_)
                    | Value::Map(_)
                    | Value::Array(_)
                    | Value::Struct(_) => json(&v),
                })
                .collect(),
        )?;
    }
    output.flush().map_err(|e| e.to_string())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
