//! Map construction, reads and immutable updates.
use super::*;
pub(super) fn supports(name: &str) -> bool {
    matches!(
        name,
        "map_from_array"
            | "map_cardinality"
            | "map_contains_key"
            | "map_delete"
            | "map_empty"
            | "map_entries_sorted"
            | "map_entries_unsorted"
            | "map_filter"
            | "map_get"
            | "map_insert"
            | "map_insert_or_replace"
            | "map_keys_sorted"
            | "map_keys_unsorted"
            | "map_replace"
            | "map_values_sorted"
            | "map_values_sorted_by_key"
            | "map_values_unsorted"
            | "$subscript_with_key"
            | "$safe_subscript_with_key"
    )
}
const DUP: &str = "duplicate map key";
const MISS: &str = "missing map key";
pub(in super::super) fn make_map(args: &[Value]) -> ResultOf<Value> {
    let mut m = BTreeMap::new();
    for [key, value] in args.as_chunks::<2>().0 {
        if m.insert(key.clone(), value.clone()).is_some() {
            return Err(DUP.into());
        }
    }
    Ok(Map(m))
}
impl Call {
    pub(super) fn map(&self, args: &[Value], row: &Row, db: &Execution<'_>) -> ResultOf<Value> {
        if args.first() == Some(&Null) {
            return Ok(Null);
        }
        match self.map_apply(args, row, db) {
            Err(e) if self.safe && matches!(e.as_str(), DUP | MISS) => Ok(Null),
            other => other,
        }
    }
    fn map_apply(&self, args: &[Value], row: &Row, db: &Execution<'_>) -> ResultOf<Value> {
        let name = self.name.as_str();
        if let ("map_from_array", [Array(entries)]) = (name, args) {
            db.work(entries.len())?;
            let mut out = BTreeMap::new();
            for pair in entries {
                let Struct(fields) = pair else {
                    return Err("expected map entry".into());
                };
                let [(_, k), (_, v)] = fields.as_slice() else {
                    return Err("expected map pair".into());
                };
                if out.insert(k.clone(), v.clone()).is_some() {
                    return Err(DUP.into());
                }
            }
            return Ok(Map(out));
        }
        let [Map(m), rest @ ..] = args else {
            return Err("expected map".into());
        };
        if !matches!(
            name,
            "map_cardinality"
                | "map_empty"
                | "map_contains_key"
                | "map_get"
                | "$subscript_with_key"
                | "$safe_subscript_with_key"
        ) {
            db.work(m.len())?
        }
        let mut scope = row.clone();
        let mut invoke = |values: &[&Value]| -> ResultOf<Value> {
            let (ids, expr) = self.lambda.as_ref().ok_or("missing map lambda")?;
            if ids.len() != values.len() {
                return Err("map lambda arity".into());
            }
            for (id, v) in ids.iter().zip(values) {
                scope.insert(*id, (**v).clone());
            }
            expr.eval(&scope, db)
        };
        Ok(match (name, rest) {
            ("map_cardinality", []) => Int(m.len() as i64),
            ("map_empty", []) => Bool(m.is_empty()),
            ("map_contains_key", [k]) => Bool(m.contains_key(k)),
            ("map_get" | "$safe_subscript_with_key", [k, rest @ ..]) => {
                m.get(k).or(rest.first()).cloned().unwrap_or(Null)
            }
            ("$subscript_with_key", [k]) => m.get(k).ok_or(MISS)?.clone(),
            ("map_keys_sorted" | "map_keys_unsorted", []) => Array(m.keys().cloned().collect()),
            ("map_values_sorted" | "map_values_sorted_by_key" | "map_values_unsorted", []) => {
                let mut values: Vec<_> = m.values().cloned().collect();
                if name == "map_values_sorted" {
                    values.sort_unstable()
                }
                Array(values)
            }
            ("map_entries_sorted" | "map_entries_unsorted", []) => Array(
                m.iter()
                    .map(|(k, v)| {
                        Struct(vec![("key".into(), k.clone()), ("value".into(), v.clone())])
                    })
                    .collect(),
            ),
            ("map_filter", []) => {
                let mut out = BTreeMap::new();
                for (k, v) in m {
                    if invoke(&[k, v])? == Bool(true) {
                        out.insert(k.clone(), v.clone());
                    }
                }
                Map(out)
            }
            ("map_delete", keys) => {
                let mut out = m.clone();
                for k in keys {
                    out.remove(k);
                }
                Map(out)
            }
            ("map_replace", keys) if self.lambda.is_some() => {
                let mut out = m.clone();
                let mut seen = BTreeSet::new();
                for k in keys {
                    if !seen.insert(k) {
                        return Err(DUP.into());
                    }
                    let v = out.get_mut(k).ok_or(MISS)?;
                    *v = invoke(&[v])?;
                }
                Map(out)
            }
            ("map_replace" | "map_insert" | "map_insert_or_replace", pairs) => {
                let mut out = m.clone();
                let mut seen = BTreeSet::new();
                for [k, v] in pairs.as_chunks::<2>().0 {
                    if !seen.insert(k) || name == "map_insert" && m.contains_key(k) {
                        return Err(DUP.into());
                    }
                    if name == "map_replace" && !m.contains_key(k) {
                        return Err(MISS.into());
                    }
                    out.insert(k.clone(), v.clone());
                }
                Map(out)
            }
            _ => return Err("unexpected map arguments".into()),
        })
    }
}
#[test]
fn maps_literals_and_catalog() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TABLE t(m MAP<INT64,STRING>);INSERT t VALUES (MAP{2:'b',1:'a'}); SELECT m[1],m[SAFE_KEY(7)],MAP_GET(m,3,'c'),MAP_CARDINALITY(m),MAP_KEYS_SORTED(m),MAP_CONTAINS_KEY(m,2) FROM t;")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("a".into()),
            Null,
            Text("c".into()),
            Int(2),
            Array(vec![Int(1), Int(2)]),
            Bool(true)
        ]]
    );
    let r=db.query("SELECT MAP_GET(MAP{x:x+1},x),MAP_GET(MAP{1:[2,3]},1),MAP_GET(MAP{1:STRUCT(8 AS n)},1).n FROM UNNEST([4]) x")?;
    assert_eq!(r.rows, [vec![Int(5), Array(vec![Int(2), Int(3)]), Int(8)]]);
    Ok(())
}
#[test]
fn maps_updates_and_lambdas() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH t AS (SELECT MAP_FROM_ARRAY([(1,'a'),(2,'b')]) m) SELECT MAP_VALUES_SORTED_BY_KEY(MAP_FILTER(m,(k,v)->k>1)),MAP_GET(MAP_REPLACE(m,1,v->UPPER(v)),1),MAP_GET(MAP_INSERT(m,3,'c'),3),MAP_EMPTY(MAP_DELETE(m,1,2)),MAP_ENTRIES_SORTED(m)[OFFSET(0)].key,MAP_GET(m,1) FROM t")?;
    assert_eq!(
        r.rows,
        [vec![
            Array(vec![Text("b".into())]),
            Text("A".into()),
            Text("c".into()),
            Bool(true),
            Int(1),
            Text("a".into())
        ]]
    );
    assert!(
        db.query("SELECT MAP_FROM_ARRAY([(1,'a'),(1,'b')])")
            .is_err()
    );
    Ok(())
}
#[test]
fn maps_folded_typed_fields() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT MAP_GET(MAP{1:NUMERIC '-1.234'},1),MAP_GET(MAP{1:BIGNUMERIC '0.00000000000000000000000000000000000001'},1), MAP_GET(MAP{1:TIME '10:30:40.111'},1),MAP_GET(MAP{1:DATETIME '1999-01-01 10:30:40.111'},1),MAP_GET(MAP{1:INTERVAL '-1-2 -3 -4:5:6' YEAR TO SECOND},1)")?;
    assert_eq!(
        r.rows,
        [vec![
            Value::Numeric("-1.234".parse()?),
            Value::Numeric(Numeric::parse(
                "0.00000000000000000000000000000000000001",
                true
            )?),
            Time("10:30:40.111".parse()?),
            DateTime("1999-01-01 10:30:40.111".parse()?),
            Interval("-1-2 -3 -4:5:6".parse()?)
        ]]
    );
    Ok(())
}
