//! A typed TSV frontend. Guest code never receives a host path.
use igata_googlesql::{Database, Table, Type, Value};
use std::{
    env, fs,
    io::{self, Write},
    process::ExitCode,
};
const USAGE: &str = "igata-googlesql [--table NAME=FILE.tsv]... 'SELECT ...'\nHeader: column:TYPE (INT64, DOUBLE, DATE, BOOL or STRING), separated by tabs. NULL is \\N.";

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

fn table(name: &str, tsv: &str) -> Result<Table, String> {
    let mut lines = tsv.lines();
    let mut columns = vec![];
    for header in lines.next().ok_or("missing table header")?.split('\t') {
        let (col, ty) = header.rsplit_once(':').ok_or("expected name:TYPE")?;
        let ty = match ty.to_ascii_uppercase().as_str() {
            "INT64" => Type::Int64,
            "DOUBLE" => Type::Double,
            "DATE" => Type::Date,
            "BOOL" => Type::Bool,
            "STRING" => Type::String,
            _ => return Err(format!("unsupported type {ty}")),
        };
        columns.push((unescape(col)?, ty));
    }
    let mut rows = vec![];
    for (i, line) in lines.enumerate() {
        let mut row = vec![];
        for (j, s) in line.split('\t').enumerate() {
            let (col, ty) = columns.get(j).ok_or("too many TSV fields")?;
            let invalid = || format!("invalid {ty:?} in {name}.{col} at line {}", i + 2);
            row.push(if s == r"\N" {
                Value::Null
            } else {
                match ty {
                    Type::Double => Value::Double(s.parse().map_err(|_| invalid())?),
                    Type::Date => Value::Date(s.parse().map_err(|_| invalid())?),
                    Type::Int64 => Value::Int(s.parse().map_err(|_| invalid())?),
                    Type::Bool => {
                        Value::Bool(s.to_ascii_lowercase().parse().map_err(|_| invalid())?)
                    }
                    Type::String => Value::Text(unescape(s)?),
                }
            });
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
    let mut args = env::args().skip(1);
    let mut tables = vec![];
    let sql = loop {
        let arg = args.next().ok_or(USAGE)?;
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--table" => {
                let spec = args.next().ok_or(USAGE)?;
                let (name, path) = spec.split_once('=').ok_or(USAGE)?;
                tables.push(table(
                    name,
                    &fs::read_to_string(path)
                        .map_err(|e| format!("cannot read table {name}: {e}"))?,
                )?);
            }
            _ => break arg,
        }
    };
    if args.next().is_some() {
        return Err(USAGE.into());
    }
    let result = Database::new(tables)?.query(&sql)?;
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
                    Value::Int(i) => i.to_string(),
                    Value::Double(n) => n.to_string(),
                    Value::Date(d) => d.to_string(),
                    Value::Text(s) => escape(&s),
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
