//! Typed VARIANT contents. Missing paths yield SQL NULL, while an existing
//! field whose value is NULL remains a non-null variant.
use super::*;

fn from_json(node: Node) -> ResultOf<Value> {
    Ok(match node {
        Nil => Null,
        Boolean(b) => Bool(b),
        Str(s) => Text(s),
        Number(s) => {
            if let Ok(i) = s.parse() {
                Int(i)
            } else if let Ok(n) = s.parse() {
                Uint64(n)
            } else {
                number(s.parse().map_err(|_| "invalid JSON number")?)?
            }
        }
        List(a) => Array(a.into_iter().map(from_json).collect::<ResultOf<_>>()?),
        Object(pairs) => Struct(
            pairs
                .into_iter()
                .map(|(k, v)| Ok((k, from_json(v)?)))
                .collect::<ResultOf<_>>()?,
        ),
    })
}
pub(crate) fn wrap(v: Value) -> ResultOf<Value> {
    match v {
        Variant(_) => Ok(v),
        Value::Json(j) => wrap(from_json(j.0)?),
        other => Ok(Variant(Box::new(other))),
    }
}
fn unbox(v: &Value) -> &Value {
    if let Variant(inner) = v { inner } else { v }
}
fn get_field<'a>(v: &'a Value, key: &Value) -> Option<&'a Value> {
    match (unbox(v), key) {
        (Struct(items), Text(k)) => items.iter().find(|(name, _)| name == k).map(|(_, x)| x),
        (Array(items), Int(i)) => items.get(usize::try_from(*i).ok()?),
        (Map(m), k) => m.get(k),
        _ => None,
    }
}
pub(crate) fn field(v: &Value, key: &Value) -> ResultOf<Value> {
    if let Value::Json(j) = v {
        return field(&from_json(j.0.clone())?, key);
    }
    get_field(v, key).cloned().map_or(Ok(Null), wrap)
}
fn label(v: &Value) -> &'static str {
    match unbox(v) {
        Null => "NULL",
        Bool(_) => "BOOL",
        Int(_) => "INT64",
        Int32(_) => "INT32",
        Uint32(_) => "UINT32",
        Uint64(_) => "UINT64",
        Double(_) => "DOUBLE",
        Float32(_) => "FLOAT",
        Text(_) => "STRING",
        Bytes(_) => "BYTES",
        Value::Numeric(n) if n.big() => "BIGNUMERIC",
        Value::Numeric(_) => "NUMERIC",
        Date(_) => "DATE",
        Time(_) => "TIME",
        DateTime(_) => "DATETIME",
        Timestamp(_) => "TIMESTAMP",
        Interval(_) => "INTERVAL",
        Array(_) => "ARRAY",
        Struct(_) | Map(_) => "OBJECT",
        Enum { .. } => "ENUM",
        Message(_) | Proto(_) => "PROTO",
        Uuid(_) => "UUID",
        Range(_) => "RANGE",
        Vector(_) => "VECTOR",
        Geography(_) => "GEOGRAPHY",
        Value::Json(_) => "JSON",
        Variant(_) => "VARIANT",
    }
}
pub(crate) fn schema(v: &Value) -> String {
    match unbox(v) {
        Struct(items) => format!(
            "OBJECT<{}>",
            items
                .iter()
                .map(|(k, v)| format!("{k} {}", schema(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Array(items) => {
            let mut types = items.iter().map(schema);
            let t = types.next().unwrap_or_else(|| "VARIANT".into());
            if types.all(|x| x == t) {
                format!("ARRAY<{t}>")
            } else {
                "ARRAY<VARIANT>".into()
            }
        }
        x => label(x).into(),
    }
}
pub(crate) fn eval(
    name: &str,
    inner: &Value,
    args: &[Value],
    db: &Execution<'_>,
) -> ResultOf<Value> {
    let parsed;
    let mut v = if let Value::Json(j) = inner {
        parsed = from_json(j.0.clone())?;
        &parsed
    } else {
        inner
    };
    match name {
        "variant_type" => return Ok(Text(label(v).into())),
        "schema_of_variant" => return Ok(Text(schema(v))),
        _ => {}
    }
    if let [Text(p)] = args {
        for step in path(p)? {
            db.work(1)?;
            let key = match step {
                Step::Index(i) => {
                    let Ok(i) = i64::try_from(i) else {
                        return Ok(Null);
                    };
                    Int(i)
                }
                Step::Key(k) => Text(k),
                _ => return Err("invalid variant path".into()),
            };
            let Some(next) = get_field(v, &key) else {
                return Ok(Null);
            };
            v = next;
        }
    }
    db.payload(v)?;
    if name == "variant_query" {
        return wrap(v.clone());
    }
    match unbox(v) {
        Null | Array(_) | Struct(_) | Map(_) => Ok(Null),
        v => cast(v.clone(), Type::String),
    }
}

#[test]
fn typed_variant_access() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH t AS (SELECT CAST(STRUCT(1 AS x,[4,5] AS a,CAST(NULL AS INT64) AS n) AS VARIANT) v) SELECT VARIANT_TYPE(v),VARIANT_TYPE(v.x),CAST(v.x AS INT64),CAST(v['a'][1] AS INT64),IS_VARIANT_NULL(v.n),v.n IS NULL,v.missing IS NULL,IS_VARIANT_NULL(v.missing),VARIANT_QUERY_STRING(v,'$.a[0]') FROM t")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("OBJECT".into()),
            Text("INT64".into()),
            Int(1),
            Int(5),
            Bool(true),
            Bool(false),
            Bool(true),
            Bool(false),
            Text("4".into())
        ]]
    );
    let r=db.query("SELECT SCHEMA_OF_VARIANT_AGG(CAST(x AS VARIANT)),SCHEMA_OF_VARIANT(CAST([1,2] AS VARIANT)) FROM UNNEST([1,2]) x")?;
    assert_eq!(
        r.rows,
        [vec![Text("INT64".into()), Text("ARRAY<INT64>".into())]]
    );
    db.script("CREATE TABLE docs(payload VARIANT); INSERT docs VALUES(CAST(JSON '{\"id\":3}' AS VARIANT))")?;
    assert_eq!(
        db.query("SELECT CAST(VARIANT_QUERY(payload,'$.id') AS INT64) FROM docs")?
            .rows,
        [vec![Int(3)]]
    );
    Ok(())
}

#[test]
fn geography_variant_schema() -> ResultOf<()> {
    let value = wrap(Geography("POINT(1 2)".into()))?;
    assert_eq!(schema(&value), "GEOGRAPHY");
    Ok(())
}

#[test]
#[cfg(target_pointer_width = "64")]
fn variant_path_index_does_not_wrap_to_map_key() -> ResultOf<()> {
    let map = Map([(Int(i64::MIN), Int(7)), (Int(i64::MAX), Int(8))]
        .into_iter()
        .collect());
    let db = Execution::new(&[]);
    let last_index = Text("$[9223372036854775807]".into());
    let oversized_index = Text("$[9223372036854775808]".into());
    assert_eq!(
        eval("variant_query", &map, &[last_index], &db)?,
        wrap(Int(8))?
    );
    assert_eq!(
        eval("variant_query", &map, &[oversized_index], &db)?,
        Null
    );
    Ok(())
}
