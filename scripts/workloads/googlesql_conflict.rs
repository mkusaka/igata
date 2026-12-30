//! Conflict actions are applied to a private candidate table, with a
//! statement-local index tracking composite keys as each row is processed.
use super::*;

enum Action {
    Ignore,
    Replace,
    Merge(Vec<usize>),
    Update {
        assignments: Vec<(usize, Update)>,
        predicate: Option<Expr>,
        current: Vec<(Column, usize)>,
        excluded: Vec<(Column, usize)>,
    },
}
pub(super) struct Conflict {
    key: Vec<usize>,
    index: BTreeMap<Vec<Value>, usize>,
    action: Action,
}

impl Analyzer {
    pub(super) fn conflict(
        &mut self,
        stmt: &[u8],
        scan: &Scan,
        table: &Table,
        rules: &TableRules,
        db: &Execution<'_>,
    ) -> ResultOf<Option<Conflict>> {
        let mode = self.num("w_1241_36", stmt)?;
        let clause = self.read("w_1241_49", stmt)?;
        if mode == 1 && clause.is_empty() {
            return Ok(None);
        }
        let (constraint, key) = rules
            .constraints
            .iter()
            .find_map(|rule| match &rule.kind {
                ConstraintKind::Primary(key) if rule.enforced => Some((&rule.name, key)),
                _ => None,
            })
            .ok_or("conflict handling requires an enforced PRIMARY KEY")?;
        let key = key
            .iter()
            .map(|name| index(table, name))
            .collect::<ResultOf<Vec<_>>>()?;
        let mut positions = |method: &str, node: &[u8]| -> ResultOf<Vec<usize>> {
            self.list(method, node)?
                .iter()
                .map(|col| index(table, &string(&self.read("w_915_9", col)?)?))
                .collect()
        };
        let action = match mode {
            2 => Action::Ignore,
            3 => Action::Replace,
            4 => Action::Merge(positions("w_1241_28", stmt)?),
            1 => {
                let targets = positions("w_1299_13", &clause)?;
                if !targets.is_empty()
                    && (targets.len() != key.len() || !key.iter().all(|x| targets.contains(x)))
                {
                    return Err("ON CONFLICT target differs from PRIMARY KEY".into());
                }
                let name = string(&self.read("w_1299_32", &clause)?)?;
                if !name.is_empty() && !constraint.eq_ignore_ascii_case(&name) {
                    return Err("unknown conflict constraint".into());
                }
                match self.num("w_1299_11", &clause)? {
                    1 => Action::Ignore,
                    2 => {
                        let Op::Table(_, columns) = &scan.op else {
                            return Err("expected target table".into());
                        };
                        let current = scan
                            .ids
                            .iter()
                            .copied()
                            .zip(columns.iter().copied())
                            .collect();
                        let incoming = self.read("w_1299_17", &clause)?;
                        let excluded = if incoming.is_empty() {
                            vec![]
                        } else {
                            let ids = self.ids("w_1375_13", &incoming)?;
                            let slots = column_offsets(&self.read("w_1421_12", &incoming)?)?;
                            if ids.len() != slots.len()
                                || slots.iter().any(|&i| i >= table.columns.len())
                            {
                                return Err("invalid excluded column mapping".into());
                            }
                            ids.into_iter().zip(slots).collect()
                        };
                        let filter = self.read("w_1299_38", &clause)?;
                        let predicate = if filter.is_empty() {
                            None
                        } else {
                            Some(self.expr(&filter)?)
                        };
                        let items = self.list("w_1299_34", &clause)?;
                        let assignments = self.assignments(items, table, &rules.columns)?;
                        Action::Update {
                            assignments,
                            predicate,
                            current,
                            excluded,
                        }
                    }
                    _ => return Err("unsupported ON CONFLICT action".into()),
                }
            }
            _ => return Err("unsupported INSERT mode".into()),
        };
        let mut conflict = Conflict {
            key,
            index: BTreeMap::new(),
            action,
        };
        for (i, row) in table.rows.iter().enumerate() {
            let values = conflict.tuple(row, db)?;
            conflict.index.insert(values, i);
        }
        Ok(Some(conflict))
    }
}

impl Conflict {
    fn tuple(&self, row: &[Value], db: &Execution<'_>) -> ResultOf<Vec<Value>> {
        db.work(self.key.len())?;
        db.bytes(64 + self.key.len() * std::mem::size_of::<Value>())?;
        self.key
            .iter()
            .map(|&i| {
                let v = &row[i];
                if *v == Null {
                    return Err("NULL in PRIMARY KEY".into());
                }
                db.payload(v)?;
                Ok(v.clone())
            })
            .collect()
    }
    pub(super) fn apply(
        &mut self,
        table: &mut Table,
        values: Vec<Value>,
        rules: &TableRules,
        outer: &Row,
        db: &Execution<'_>,
    ) -> ResultOf<Option<(usize, &'static str)>> {
        let key = self.tuple(&values, db)?;
        let Some(&i) = self.index.get(&key) else {
            let index = table.rows.len();
            self.index.insert(key, index);
            table.rows.push(values);
            return Ok(Some((index, "INSERT")));
        };
        let old = &table.rows[i];
        let mut output = match &self.action {
            Action::Ignore => return Ok(None),
            Action::Replace => values,
            Action::Merge(columns) => {
                let mut out = old.clone();
                for &c in columns {
                    out[c] = values[c].clone()
                }
                out
            }
            Action::Update {
                current,
                excluded,
                assignments,
                predicate,
            } => {
                let mut scope = outer.clone();
                for &(id, col) in current {
                    scope.insert(id, old[col].clone())
                }
                for &(id, col) in excluded {
                    scope.insert(id, values[col].clone())
                }
                if let Some(test) = predicate
                    && test.eval(&scope, db)? != Bool(true)
                {
                    return Ok(None);
                }
                let mut out = old.clone();
                for (col, op) in assignments {
                    op.apply(&mut out[*col], &scope, db)?
                }
                out
            }
        };
        match &self.action {
            Action::Update { assignments, .. } => rules.updated(&mut output, db, assignments)?,
            Action::Replace => {}
            _ => rules.generate(&mut output, db)?,
        }
        let next_key = self.tuple(&output, db)?;
        if key != next_key {
            self.index.remove(&key);
            if self.index.insert(next_key, i).is_some() {
                return Err("duplicate PRIMARY KEY after update".into());
            }
        }
        table.rows[i] = output;
        Ok(Some((i, "UPDATE")))
    }
}

#[test]
fn conflict_modes_and_replacement_defaults() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(id INT64 PRIMARY KEY,x INT64,s STRING DEFAULT 'd')")?;
    db.execute("INSERT t VALUES(1,10,'keep')")?;
    assert_eq!(
        db.execute("INSERT OR IGNORE t VALUES(1,99,'bad'),(2,7,'z')")?,
        1
    );
    db.execute("INSERT OR UPDATE t(id,x) VALUES(1,11)")?;
    db.execute("INSERT OR REPLACE t(id,x) VALUES(2,8)")?;
    assert_eq!(
        db.query("SELECT * FROM t ORDER BY id")?.rows,
        [
            vec![Int(1), Int(11), Text("keep".into())],
            vec![Int(2), Int(8), Text("d".into())]
        ]
    );
    Ok(())
}
#[test]
fn conflict_predicates_generated_columns_and_rollback() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE t(id INT64 PRIMARY KEY,x INT64,y INT64 AS (x+1));INSERT t(id,x) VALUES(1,2),(2,9);")?;
    let n=db.execute("INSERT t(id,x) VALUES(1,4),(2,5),(3,8) ON CONFLICT (id) DO UPDATE SET x=t.x+excluded.x WHERE excluded.x>t.x")?;
    assert_eq!(n, 2);
    assert_eq!(
        db.execute("INSERT t(id,x) VALUES(2,0) ON CONFLICT DO NOTHING")?,
        0
    );
    let before = db.tables().to_vec();
    assert!(
        db.execute(
            "INSERT t(id,x) VALUES(9,1),(2,0) ON CONFLICT (id) DO UPDATE SET x=DIV(1,excluded.x)"
        )
        .is_err()
    );
    assert_eq!(db.tables(), before);
    assert_eq!(
        db.query("SELECT id,x,y FROM t ORDER BY id")?.rows,
        [
            vec![Int(1), Int(6), Int(7)],
            vec![Int(2), Int(9), Int(10)],
            vec![Int(3), Int(8), Int(9)]
        ]
    );
    Ok(())
}
