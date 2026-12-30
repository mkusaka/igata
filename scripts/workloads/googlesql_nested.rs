//! Nested updates resolve a target path once. All operands read the
//! original row, including when several fields are assigned simultaneously.
use super::*;

pub(super) struct Update {
    path: Vec<usize>,
    value: Write,
}

enum Write {
    Regenerate,
    Set(Expr),
    Elements(Box<Elements>),
}

struct Elements {
    id: Column,
    indices: Vec<(Expr, Update)>,
    deletes: Vec<Where>,
    updates: Vec<(Where, Vec<Update>)>,
    inserts: Vec<(Source, Expected)>,
}

pub(super) struct Expected(Option<Expr>);

impl Expected {
    pub(super) fn check(&self, count: usize, row: &Row, db: &Execution<'_>) -> ResultOf<()> {
        if let Some(expected) = &self.0
            && expected.eval(row, db)? != Int(count as i64)
        {
            return Err(format!(
                "ASSERT_ROWS_MODIFIED failed, modified {count} rows"
            ));
        }
        Ok(())
    }
}

struct Where {
    offset: Option<Column>,
    predicate: Expr,
    expected: Expected,
}
enum Source {
    Values(Vec<Expr>),
    Query(Box<Scan>, Column),
}

impl Where {
    fn matches(&self, pos: usize, row: &mut Row, db: &Execution<'_>) -> ResultOf<bool> {
        db.work(1)?;
        if let Some(id) = self.offset {
            row.insert(id, Int(pos as i64))
        }
        Ok(self.predicate.eval(row, db)? == Bool(true))
    }
}

impl Update {
    pub(super) fn regenerate(&self) -> bool {
        matches!(self.value, Write::Regenerate)
    }
    pub(super) fn apply(
        &self,
        mut value: &mut Value,
        row: &Row,
        db: &Execution<'_>,
    ) -> ResultOf<()> {
        for i in &self.path {
            let Struct(fields) = value else {
                return Err("cannot update a field of a null struct".into());
            };
            value = &mut fields.get_mut(*i).ok_or("invalid update path")?.1;
        }
        match &self.value {
            Write::Regenerate => {}
            Write::Set(expr) => *value = expr.eval(row, db)?,
            Write::Elements(edits) => {
                let Array(items) = value else {
                    return Err("cannot update a null array".into());
                };
                edits.apply(items, row, db)?;
            }
        }
        Ok(())
    }
}
impl Elements {
    fn apply(&self, items: &mut Vec<Value>, outer: &Row, db: &Execution<'_>) -> ResultOf<()> {
        if !self.indices.is_empty() {
            let mut unique = BTreeSet::new();
            for (index, edit) in &self.indices {
                db.work(1)?;
                let Int(i) = index.eval(outer, db)? else {
                    return Err("null array update offset".into());
                };
                if !unique.insert(i) {
                    return Err("duplicate array update offset".into());
                }
                let value = usize::try_from(i)
                    .ok()
                    .and_then(|i| items.get_mut(i))
                    .ok_or("array update offset out of bounds")?;
                let mut bound = outer.clone();
                bound.insert(self.id, value.clone());
                edit.apply(value, &bound, db)?;
            }
            return Ok(());
        }
        db.work(items.len())?;
        let mut removed = vec![0; self.deletes.len()];
        let mut changed = vec![0; self.updates.len()];
        let mut out = Vec::with_capacity(items.len());
        // A deleted element never reaches UPDATE. Offsets still address the
        // original array. New insertions are not visible to any predicates.
        'item: for (i, mut value) in items.drain(..).enumerate() {
            let mut row = outer.clone();
            row.insert(self.id, value.clone());
            for (condition, count) in self.deletes.iter().zip(&mut removed) {
                if condition.matches(i, &mut row, db)? {
                    *count += 1;
                    continue 'item;
                }
            }
            let mut found = None;
            for ((condition, updates), count) in self.updates.iter().zip(&mut changed) {
                if condition.matches(i, &mut row, db)? && found.replace((updates, count)).is_some()
                {
                    return Err("multiple UPDATE clauses matched one array element".into());
                }
            }
            if let Some((edits, count)) = found {
                *count += 1;
                for edit in edits {
                    edit.apply(&mut value, &row, db)?
                }
            }
            out.push(value);
        }
        for (condition, n) in self.deletes.iter().zip(removed) {
            condition.expected.check(n, outer, db)?;
        }
        for ((condition, _), n) in self.updates.iter().zip(changed) {
            condition.expected.check(n, outer, db)?;
        }
        for (source, expected) in &self.inserts {
            let before = out.len();
            let mut append = |value| -> ResultOf<()> {
                db.work(1)?;
                db.bytes(std::mem::size_of::<Value>())?;
                db.payload(&value)?;
                out.push(value);
                Ok(())
            };
            match source {
                Source::Values(values) => {
                    for v in values {
                        append(v.eval(outer, db)?)?
                    }
                }
                Source::Query(query, id) => {
                    for row in query.rows(db, outer)? {
                        append(lookup(&row, *id)?)?
                    }
                }
            }
            expected.check(out.len() - before, outer, db)?;
        }
        *items = out;
        Ok(())
    }
}
impl Analyzer {
    pub(super) fn assert_rows(&mut self, method: &str, node: &[u8]) -> ResultOf<Expected> {
        let assertion = self.read(method, node)?;
        if assertion.is_empty() {
            return Ok(Expected(None));
        }
        let rows = self.read("w_887_11", &assertion)?;
        Ok(Expected(Some(self.expr(&rows)?)))
    }

    fn target(&mut self, item: &[u8]) -> ResultOf<(Handle, Vec<usize>)> {
        let mut target = self.read("w_1441_40", item)?;
        let mut path = vec![];
        while self.num("w_1293_23", &target)? == 16 {
            if path.len() >= 32 {
                return Err("update path too deep".into());
            }
            path.push(self.num("w_1125_12", &target)? as usize);
            target = self.read("w_1125_8", &target)?;
        }
        if self.num("w_1293_23", &target)? != 7 {
            return Err("expected a field or column target".into());
        }
        path.reverse();
        Ok((self.read("w_925_6", &target)?, path))
    }
    pub(super) fn assignments(
        &mut self,
        items: Vec<Handle>,
        table: &Table,
        rules: &[ColumnRule],
    ) -> ResultOf<Vec<(usize, Update)>> {
        let mut updates = vec![];
        for item in items {
            let (col, path) = self.target(&item)?;
            let name = string(&self.read("w_915_9", &col)?)?;
            let pos = index(table, &name)?;
            updates.push((pos, self.update(&item, path, &rules[pos], 0)?));
        }
        Ok(updates)
    }
    fn element_update(&mut self, node: &[u8], id: Column, depth: u8) -> ResultOf<Update> {
        let (col, path) = self.target(node)?;
        if self.num("w_915_8", &col)? != id {
            return Err("unknown nested update target".into());
        }
        self.update(node, path, &ColumnRule::default(), depth + 1)
    }
    fn nested_where(&mut self, s: &[u8], offset: &str, method: &str) -> ResultOf<Where> {
        let holder = self.read(offset, s)?;
        let offset = if holder.is_empty() {
            None
        } else {
            Some(self.column("w_922_6", &holder)?)
        };
        let expr = self.read(method, s)?;
        Ok(Where {
            offset,
            predicate: self.expr(&expr)?,
            expected: self.assert_rows(
                if method == "w_1447_70" {
                    "w_1447_14"
                } else {
                    "w_1023_11"
                },
                s,
            )?,
        })
    }
    fn nested_insert(&mut self, s: &[u8]) -> ResultOf<Source> {
        self.reject_clauses(s, &["w_1241_32", "w_1241_49", "w_1241_77", "w_1241_102"])?;
        if self.num("w_1241_36", s)? != 1 {
            return Err("unsupported nested INSERT mode".into());
        }
        let query = self.read("w_1241_51", s)?;
        if !query.is_empty() {
            let ids = self.ids("w_1241_52", s)?;
            let [id] = ids.as_slice() else {
                return Err("nested query width mismatch".into());
            };
            return Ok(Source::Query(Box::new(self.scan(&query)?), *id));
        }
        let mut values = vec![];
        for item in self.list("w_1241_79", s)? {
            let cells = self.list("w_1237_13", &item)?;
            let [cell] = cells.as_slice() else {
                return Err("nested INSERT width mismatch".into());
            };
            let expr = self.read("w_1015_12", cell)?;
            values.push(self.expr(&expr)?)
        }
        Ok(Source::Values(values))
    }
    fn update(
        &mut self,
        item: &[u8],
        path: Vec<usize>,
        rule: &ColumnRule,
        depth: u8,
    ) -> ResultOf<Update> {
        if depth >= 32 {
            return Err("nested DML exceeds 32 levels".into());
        }
        let val = self.read("w_1441_38", item)?;
        if !val.is_empty() {
            let expr = self.read("w_1015_12", &val)?;
            if path.is_empty() && rule.by_default && self.num("w_1293_23", &expr)? == 61 {
                return Ok(Update {
                    path,
                    value: Write::Regenerate,
                });
            }
            let val = if path.is_empty() {
                self.dml_value(&expr, rule)?
            } else {
                self.expr(&expr)?
            };
            return Ok(Update {
                path,
                value: Write::Set(val),
            });
        }
        let holder = self.read("w_1441_16", item)?;
        let id = self.column("w_922_6", &holder)?;
        let mut indices = vec![];
        for element in self.list("w_1441_42", item)? {
            if self.num("w_1442_18", &element)? != 2 {
                return Err("unsupported array subscript mode".into());
            }
            let index = self.read("w_1442_15", &element)?;
            let inner = self.read("w_1442_17", &element)?;
            indices.push((self.expr(&index)?, self.element_update(&inner, id, depth)?));
        }
        let mut deletes = vec![];
        for delete in self.list("w_1441_12", item)? {
            self.reject_clauses(&delete, &["w_1023_28", "w_1023_42"])?;
            deletes.push(self.nested_where(&delete, "w_1023_9", "w_1023_44")?);
        }
        let mut updates = vec![];
        for update in self.list("w_1441_46", item)? {
            self.reject_clauses(&update, &["w_1447_20", "w_1447_42", "w_1447_58"])?;
            let condition = self.nested_where(&update, "w_1447_12", "w_1447_70")?;
            let mut edits = vec![];
            for inner in self.list("w_1447_66", &update)? {
                edits.push(self.element_update(&inner, id, depth)?)
            }
            updates.push((condition, edits));
        }
        let inserts = self
            .list("w_1441_18", item)?
            .iter()
            .map(|x| Ok((self.nested_insert(x)?, self.assert_rows("w_1241_18", x)?)))
            .collect::<ResultOf<Vec<_>>>()?;
        if !indices.is_empty()
            && (!inserts.is_empty() || !updates.is_empty() || !deletes.is_empty())
        {
            return Err("conflicting array modifications".into());
        }
        Ok(Update {
            path,
            value: Write::Elements(Box::new(Elements {
                id,
                indices,
                deletes,
                updates,
                inserts,
            })),
        })
    }
}

#[test]
fn nested_modifications_use_original_offsets() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(id INT64,a ARRAY<INT64>)")?;
    db.execute("INSERT t VALUES(10,[4,-2,8]),(20,[0,1])")?;
    db.execute("UPDATE t SET (DELETE a AS x WHERE x<0), (UPDATE a AS y WITH OFFSET AS pos SET y=y+id+pos WHERE y>0), (INSERT a VALUES (id),(2)) WHERE TRUE")?;
    let values = |a: &[i64]| Array(a.iter().map(|&i| Int(i)).collect());
    assert_eq!(
        db.query("SELECT a FROM t ORDER BY id")?.rows,
        [
            vec![values(&[14, 20, 10, 2])],
            vec![values(&[0, 22, 20, 2])]
        ]
    );
    db.execute("UPDATE t SET (INSERT a SELECT 1) WHERE id=10")?;
    db.execute("UPDATE t SET a[OFFSET(0)]=a[OFFSET(1)], a[OFFSET(1)]=a[OFFSET(0)] WHERE id=10")?;
    assert_eq!(
        db.query("SELECT a FROM t WHERE id=10")?.rows,
        [vec![values(&[20, 14, 10, 2, 1])]]
    );
    let original = db.tables().to_vec();
    for sql in [
        "UPDATE t SET a[OFFSET(4)]=9 WHERE TRUE",
        "UPDATE t SET a[OFFSET(0)]=9, a[OFFSET(id-20)]=8 WHERE id=20",
        "UPDATE t SET (UPDATE a AS x SET x=2 WHERE x>0),(UPDATE a AS y SET y=3 WHERE y>1) WHERE TRUE",
    ] {
        assert!(db.execute(sql).is_err(), "{sql}");
        assert_eq!(db.tables(), original);
    }
    Ok(())
}

#[test]
fn nested_struct_and_array_fields() -> ResultOf<()> {
    const PAIR: Type = Type::Struct(&[("x", Type::Int64), ("y", Type::Int64)]);
    let pair = |x, y| Struct(vec![("x".into(), Int(x)), ("y".into(), Int(y))]);
    let mut db = Database::new(vec![Table {
        name: "t".into(),
        columns: vec![("p".into(), PAIR), ("a".into(), Type::Array(&PAIR))],
        rows: vec![vec![pair(1, 2), Array(vec![pair(3, 4), pair(5, 6)])]],
    }])?;
    db.execute("UPDATE t SET p.x=p.y,p.y=p.x,a[OFFSET(1)].x=p.x WHERE TRUE")?;
    db.execute("UPDATE t SET (UPDATE a AS e SET e.y=e.x+1 WHERE e.x<3) WHERE TRUE")?;
    assert_eq!(
        db.tables()[0].rows,
        [vec![pair(2, 1), Array(vec![pair(3, 4), pair(1, 2)])]]
    );
    Ok(())
}

#[test]
fn nested_modified_count_checks_before_commit() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TEMP TABLE d(a ARRAY<INT64>)")?;
    db.execute("INSERT d VALUES([1,2]),([2]) ASSERT_ROWS_MODIFIED 2")?;
    db.execute("UPDATE d SET (DELETE a AS x WHERE x=2 ASSERT_ROWS_MODIFIED 1), (INSERT a VALUES(7) ASSERT_ROWS_MODIFIED 1) WHERE TRUE ASSERT_ROWS_MODIFIED 2")?;
    let original = db.tables().to_vec();
    for sql in [
        "UPDATE d SET (UPDATE a AS x SET x=5 WHERE TRUE ASSERT_ROWS_MODIFIED 2) WHERE TRUE",
        "DELETE d WHERE TRUE ASSERT_ROWS_MODIFIED 1",
        "INSERT d VALUES ([3]) ASSERT_ROWS_MODIFIED 2",
        "UPDATE d SET a=[] WHERE TRUE ASSERT_ROWS_MODIFIED 1",
    ] {
        let err = db.execute(sql).unwrap_err();
        assert!(err.contains("ASSERT_ROWS_MODIFIED failed"), "{sql}: {err}");
        assert_eq!(db.tables(), original);
    }
    Ok(())
}
