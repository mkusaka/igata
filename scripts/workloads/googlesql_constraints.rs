//! Table constraints keep owned expression plans and column names, never guest handles.
use super::*;
use ConstraintKind::*;

impl Constraint {
    fn label(&self) -> &str {
        if self.name.is_empty() {
            "(unnamed)"
        } else {
            &self.name
        }
    }
}

impl TableRules {
    pub(super) fn depends_on(&self, pos: usize) -> bool {
        self.columns[pos].id.is_some_and(|id| {
            self.constraints
                .iter()
                .any(|c| matches!(&c.kind,Check(f) if f.inputs.contains(&id)))
                || self.columns.iter().any(|col| {
                    col.generated
                        .as_ref()
                        .is_some_and(|f| f.inputs.contains(&id))
                })
        })
    }
    // Generated expressions can refer to columns declared later. Resolve a
    // dependency order once per schema version using analyzer column IDs.
    pub(super) fn plan(&mut self) -> ResultOf<()> {
        self.constrained = self
            .columns
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.bounds.map(|_| i))
            .collect();
        self.order.clear();
        let mut resolved = BTreeSet::new();
        let mut pending = vec![];
        for (i, c) in self.columns.iter().enumerate() {
            if let Some(id) = c.id {
                if let Some(f) = &c.generated {
                    pending.push((i, id, &f.inputs));
                } else {
                    resolved.insert(id);
                }
            }
        }
        while !pending.is_empty() {
            let prev = pending.len();
            pending.retain(|&(index, id, inputs)| {
                if !inputs.is_subset(&resolved) {
                    return true;
                }
                self.order.push(index);
                resolved.insert(id);
                false
            });
            if pending.len() == prev {
                return Err("unresolved generated column dependency".into());
            }
        }
        if self
            .layout
            .iter()
            .any(|key| !key.inputs.is_subset(&resolved))
        {
            return Err("cannot remove a table layout column".into());
        }
        Ok(())
    }

    // Group equal partition keys and cluster within each partition.
    // Evaluate keys before publishing the new table or changing any row.
    pub(super) fn arrange(&self, table: &mut Table, db: &Execution<'_>) -> ResultOf<()> {
        if self.layout.is_empty() {
            return Ok(());
        }
        db.work(
            table
                .rows
                .len()
                .saturating_mul(self.columns.len() + self.layout.len()),
        )?;
        db.bytes(
            table
                .rows
                .len()
                .saturating_mul(self.layout.len())
                .saturating_mul(std::mem::size_of::<Value>()),
        )?;
        let mut keyed = Vec::with_capacity(table.rows.len());
        for values in table.rows.drain(..) {
            let mut row = Row::default();
            for (col, v) in self.columns.iter().zip(&values) {
                if let Some(id) = col.id {
                    row.insert(id, v.clone())
                }
            }
            let key = self
                .layout
                .iter()
                .map(|k| k.expr.eval(&row, db))
                .collect::<ResultOf<Vec<_>>>()?;
            for item in &key {
                db.payload(item)?;
            }
            keyed.push((key, values));
        }
        keyed.sort_by(|a, b| a.0.cmp(&b.0));
        table.rows.extend(keyed.into_iter().map(|(_, v)| v));
        Ok(())
    }
    pub(super) fn generate(&self, values: &mut [Value], db: &Execution<'_>) -> ResultOf<()> {
        self.generate_for(values, db, |_, rule| !rule.by_default)
    }
    pub(super) fn updated(
        &self,
        values: &mut [Value],
        db: &Execution<'_>,
        updates: &[(usize, Update)],
    ) -> ResultOf<()> {
        for (col, op) in updates {
            if op.regenerate()
                && let Some(id) = &self.columns[*col].identity
            {
                values[*col] = id.issue()?;
            }
        }
        self.generate_for(values, db, |i, r| {
            !r.by_default || updates.iter().any(|(j, op)| i == *j && op.regenerate())
        })
    }
    pub(super) fn generate_for(
        &self,
        values: &mut [Value],
        db: &Execution<'_>,
        needs: impl Fn(usize, &ColumnRule) -> bool,
    ) -> ResultOf<()> {
        if values.len() != self.columns.len() {
            return Err("column count mismatch".into());
        }
        for &i in &self.constrained {
            if self.columns[i].generated.is_none() {
                self.columns[i].fit(&mut values[i])?
            }
        }
        if self.order.is_empty() {
            return Ok(());
        }
        db.work(values.len())?;
        let mut row = Row::default();
        for (rule, value) in self.columns.iter().zip(values.iter()) {
            if rule.generated.is_none()
                && let Some(id) = rule.id
            {
                row.insert(id, value.clone());
            }
        }
        for &i in &self.order {
            let rule = &self.columns[i];
            let f = rule
                .generated
                .as_ref()
                .ok_or("missing generated expression")?;
            let mut value = if needs(i, rule) {
                f.expr.eval(&row, db)?
            } else {
                values[i].clone()
            };
            rule.fit(&mut value)?;
            db.payload(&value)?;
            row.insert(rule.id.ok_or("missing generated column ID")?, value.clone());
            values[i] = value;
        }
        Ok(())
    }

    pub(super) fn add(&mut self, constraint: Constraint, if_missing: bool) -> ResultOf<()> {
        if self.constraints.iter().any(|c| {
            (matches!(c.kind, Primary(_)) && matches!(constraint.kind, Primary(_)))
                || (!c.name.is_empty() && c.name.eq_ignore_ascii_case(&constraint.name))
        }) {
            return if if_missing {
                Ok(())
            } else {
                Err("duplicate table constraint".into())
            };
        }
        self.constraints.push(constraint);
        Ok(())
    }
    pub(super) fn remove(&mut self, name: Option<&str>, if_exists: bool) -> ResultOf<()> {
        if let Some(pos) = self.constraints.iter().position(|c| match name {
            Some(s) => c.name.eq_ignore_ascii_case(s),
            None => matches!(c.kind, Primary(_)),
        }) {
            self.constraints.remove(pos);
        } else if !if_exists {
            return Err("unknown table constraint".into());
        }
        Ok(())
    }
}

pub(super) fn rename(rules: &mut Rules, i: usize, table: &str, column: Option<&str>, new: &str) {
    let update = |list: &mut Vec<String>| {
        if let Some(name) = column {
            for n in list {
                if name.eq_ignore_ascii_case(n) {
                    *n = new.to_owned();
                }
            }
        }
    };
    for (j, rule) in rules.iter_mut().enumerate() {
        for c in &mut rule.constraints {
            match &mut c.kind {
                Primary(names) if i == j => update(names),
                Foreign {
                    local,
                    target,
                    remote,
                    ..
                } => {
                    if i == j {
                        update(local)
                    }
                    if table.eq_ignore_ascii_case(target) {
                        if column.is_some() {
                            update(remote)
                        } else {
                            *target = new.to_owned()
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

impl Analyzer {
    pub(super) fn formula(&mut self, node: &[u8]) -> ResultOf<Rc<Formula>> {
        self.inputs = Some(BTreeSet::new());
        let result = self.expr(node);
        let inputs = self.inputs.take().unwrap_or_default();
        Ok(Rc::new(Formula {
            expr: result?,
            inputs,
        }))
    }

    fn names(&mut self, method: &str, node: &[u8]) -> ResultOf<Vec<String>> {
        self.list(method, node)?
            .iter()
            .map(|item| string(item))
            .collect()
    }
    pub(super) fn key(&mut self, node: &[u8], db: &Execution<'_>) -> ResultOf<Constraint> {
        match self.num("w_1293_23", node)? {
            93 => {
                self.reject_clauses(node, &["w_1329_25"])?;
                Ok(Constraint {
                    name: string(&self.read("w_1329_19", node)?)?,
                    enforced: self.num("w_1329_37", node)? == 0,
                    kind: Primary(self.names("w_1329_11", node)?),
                })
            }
            111 => {
                self.reject_clauses(node, &["w_1097_25"])?;
                if self.num("w_1097_14", node)? != 1 || self.num("w_1097_57", node)? != 1 {
                    return Err("only NO ACTION foreign keys are supported".into());
                }
                let full = match self.num("w_1097_18", node)? {
                    1 => false,
                    2 => true,
                    _ => return Err("unsupported FOREIGN KEY match mode".into()),
                };
                let handle = self.read("w_1097_33", node)?;
                let ptr = take_field(10, &handle)?.0;
                let pos = self
                    .tables
                    .iter()
                    .position(|h| h == ptr)
                    .ok_or("unregistered reference table")?;
                let target = &db.tables[pos];
                let data = self.read("w_1097_29", node)?;
                let remote = column_offsets(&data)?
                    .into_iter()
                    .map(|n| {
                        target
                            .columns
                            .get(n)
                            .map(|(name, _)| name.clone())
                            .ok_or("invalid foreign key offset".to_string())
                    })
                    .collect::<ResultOf<_>>()?;
                Ok(Constraint {
                    name: string(&self.read("w_1097_12", node)?)?,
                    enforced: self.num("w_1097_16", node)? != 0,
                    kind: Foreign {
                        local: self.names("w_1097_35", node)?,
                        target: target.name.clone(),
                        remote,
                        full,
                    },
                })
            }
            _ => Err("unsupported table constraint".into()),
        }
    }
    pub(super) fn check(&mut self, node: &[u8]) -> ResultOf<Constraint> {
        self.reject_clauses(node, &["w_909_17"])?;
        let expression = self.read("w_909_13", node)?;
        Ok(Constraint {
            name: string(&self.read("w_909_9", node)?)?,
            enforced: self.num("w_909_11", node)? != 0,
            kind: Check(self.formula(&expression)?),
        })
    }
}

fn offsets(table: &Table, names: &[String]) -> ResultOf<Vec<usize>> {
    if names.is_empty() {
        return Err("empty key".into());
    }
    let mut seen = BTreeSet::new();
    names
        .iter()
        .map(|name| {
            let i = index(table, name)?;
            if matches!(table.columns[i].1, Type::Struct(_) | Type::Array(_)) || !seen.insert(i) {
                return Err(format!("invalid key column {name}"));
            }
            Ok(i)
        })
        .collect()
}
fn tuple<'a>(row: &'a [Value], positions: &[usize]) -> Vec<&'a Value> {
    positions.iter().map(|&i| &row[i]).collect()
}
fn key_set<'a>(
    db: &Execution<'_>,
    table: &'a Table,
    cols: &[usize],
    primary: bool,
) -> ResultOf<BTreeSet<Vec<&'a Value>>> {
    db.work(table.rows.len().saturating_mul(cols.len()))?;
    db.bytes(
        table
            .rows
            .len()
            .saturating_mul(64 + std::mem::size_of_val(cols)),
    )?;
    let mut set = BTreeSet::new();
    for row in &table.rows {
        let key = tuple(row, cols);
        if key.contains(&&Null) {
            if primary {
                return Err(format!("NULL in PRIMARY KEY of {}", table.name));
            }
        } else if !set.insert(key) && primary {
            return Err(format!("duplicate PRIMARY KEY in {}", table.name));
        }
    }
    Ok(set)
}

// Validate a candidate schema or a single table replacement. Rechecking
// incoming references also catches DELETE, TRUNCATE and parent key updates.
pub(super) fn check_catalog(
    tables: &[Table],
    rules: &Rules,
    replacement: Option<(usize, &Table)>,
) -> ResultOf<()> {
    let db = Execution::new(tables);
    let mut view = tables.iter().collect::<Vec<_>>();
    if let Some((i, t)) = replacement {
        view[i] = t
    }
    for (i, (&table, rule)) in view.iter().zip(rules).enumerate() {
        let changed = replacement.is_none_or(|(j, _)| i == j);
        if changed {
            enforce(table, &rule.columns)?;
        }
        for c in &rule.constraints {
            match &c.kind {
                Primary(names) if changed => {
                    let cols = offsets(table, names)?;
                    if c.enforced {
                        key_set(&db, table, &cols, true)?;
                    }
                }
                Check(expr) if changed && c.enforced => {
                    db.work(table.rows.len().saturating_mul(rule.columns.len()))?;
                    for values in &table.rows {
                        let mut row = Row::default();
                        for (col, value) in rule.columns.iter().zip(values) {
                            if let Some(id) = col.id {
                                row.insert(id, value.clone())
                            }
                        }
                        match expr.expr.eval(&row, &db)? {
                            Bool(true) | Null => {}
                            Bool(false) => {
                                return Err(format!(
                                    "CHECK constraint {} failed on {}",
                                    c.label(),
                                    table.name
                                ));
                            }
                            _ => return Err("CHECK must evaluate to BOOL".into()),
                        }
                    }
                }
                Foreign {
                    local,
                    target,
                    remote,
                    full,
                } => {
                    if !changed
                        && !replacement.is_some_and(|(_, t)| target.eq_ignore_ascii_case(&t.name))
                    {
                        continue;
                    }
                    let parent = view
                        .iter()
                        .find(|t| target.eq_ignore_ascii_case(&t.name))
                        .ok_or_else(|| format!("FOREIGN KEY references missing table {target}"))?;
                    let src = offsets(table, local)?;
                    let dst = offsets(parent, remote)?;
                    if src.len() != dst.len()
                        || src
                            .iter()
                            .zip(&dst)
                            .any(|(&a, &b)| table.columns[a].1 != parent.columns[b].1)
                    {
                        return Err("FOREIGN KEY type mismatch".into());
                    }
                    if !c.enforced {
                        continue;
                    }
                    let keys = key_set(&db, parent, &dst, false)?;
                    db.work(table.rows.len().saturating_mul(src.len()))?;
                    for row in &table.rows {
                        let key = tuple(row, &src);
                        if key.contains(&&Null) && (!*full || key.iter().all(|v| **v == Null)) {
                            continue;
                        }
                        if !keys.contains(&key) {
                            return Err(format!(
                                "FOREIGN KEY {} failed on {}",
                                c.label(),
                                table.name
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

#[test]
fn composite_primary_and_check() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(id INT64, label STRING, qty INT64, PRIMARY KEY(id,label), CONSTRAINT positive CHECK(qty>0))")?;
    db.execute("INSERT t VALUES (1,'a',NULL),(1,'b',2)")?;
    let before = db.tables().to_vec();
    for (stmt, msg) in [
        ("INSERT t VALUES (2,'a',1),(1,'b',3)", "PRIMARY KEY"),
        ("UPDATE t SET label='x' WHERE TRUE", "PRIMARY KEY"),
        ("INSERT t VALUES (NULL,'c',2)", "PRIMARY KEY"),
        ("UPDATE t SET qty=0 WHERE TRUE", "CHECK"),
    ] {
        let error = db.execute(stmt).unwrap_err();
        assert!(error.contains(msg), "{error}");
        assert_eq!(db.tables(), before);
    }
    db.execute("ALTER TABLE t RENAME COLUMN label TO name")?;
    db.execute("ALTER TABLE t RENAME COLUMN qty TO units")?;
    assert!(db.execute("UPDATE t SET units=-1 WHERE TRUE").is_err());
    db.execute("ALTER TABLE t DROP CONSTRAINT positive")?;
    db.execute("ALTER TABLE t DROP PRIMARY KEY")?;
    db.execute("UPDATE t SET units=-1, name='c' WHERE TRUE")?;
    assert!(
        db.execute("ALTER TABLE t ADD PRIMARY KEY (id,name)")
            .is_err()
    );
    db.execute("ALTER TABLE t ADD PRIMARY KEY (id,name) NOT ENFORCED")?;
    db.execute("INSERT t VALUES (1,'c',NULL)")?;
    Ok(())
}

#[test]
fn referential_integrity_and_rollback() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE p(id INT64 PRIMARY KEY)")?;
    db.execute("INSERT p VALUES(1),(2)")?;
    db.execute("CREATE TABLE c(ref_id INT64, CONSTRAINT fk FOREIGN KEY(ref_id) REFERENCES p(id))")?;
    db.execute("INSERT c VALUES(1),(1),(NULL)")?;
    let before = db.tables().to_vec();
    for statement in [
        "DELETE p WHERE id=1",
        "TRUNCATE TABLE p",
        "DROP TABLE p",
        "UPDATE p SET id=9 WHERE id=1",
        "INSERT c VALUES(2),(3)",
        "ALTER TABLE c DROP COLUMN ref_id",
        "ALTER TABLE p ALTER COLUMN id SET DATA TYPE DOUBLE",
        "CREATE OR REPLACE TABLE p AS SELECT 3 AS id",
    ] {
        assert!(db.execute(statement).is_err(), "{statement}");
        assert_eq!(db.tables(), before);
    }
    db.execute("ALTER TABLE p RENAME COLUMN id TO num")?;
    db.execute("ALTER TABLE p RENAME TO parent")?;
    db.execute("ALTER TABLE c RENAME COLUMN ref_id TO num")?;
    db.execute("DELETE parent WHERE num=2")?;
    assert!(
        db.transaction(|tx| {
            tx.execute("INSERT parent VALUES(3)")?;
            tx.execute("INSERT c VALUES(3)")?;
            tx.execute("DELETE parent WHERE num=1")
        })
        .is_err()
    );
    assert_eq!(db.tables()[0].rows, [vec![Int(1)]]);
    assert!(db.execute("INSERT c VALUES(3)").is_err());
    db.execute("ALTER TABLE c DROP CONSTRAINT fk")?;
    db.execute("INSERT c VALUES(3)")?;
    assert!(
        db.execute("ALTER TABLE c ADD CONSTRAINT fk FOREIGN KEY (num) REFERENCES parent(num)")
            .is_err()
    );
    db.execute(
        "ALTER TABLE c ADD CONSTRAINT fk FOREIGN KEY (num) REFERENCES parent(num) NOT ENFORCED",
    )?;
    db.execute("DELETE parent WHERE TRUE")?;
    Ok(())
}

#[test]
fn full_match_and_unenforced_checks() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE p(a INT64,b STRING, PRIMARY KEY(a,b))")?;
    db.execute("INSERT p VALUES(1,'b')")?;
    db.execute("CREATE TABLE c(x INT64,y STRING, FOREIGN KEY(x,y) REFERENCES p(a,b) MATCH FULL, CHECK(x<0) NOT ENFORCED)")?;
    db.execute("INSERT c VALUES (NULL,NULL),(1,'b')")?;
    assert!(
        db.execute("INSERT c VALUES(1,NULL)")
            .unwrap_err()
            .contains("FOREIGN KEY")
    );
    assert!(
        db.execute("CREATE TABLE d(x INT64, FOREIGN KEY(x) REFERENCES p(a) ON DELETE CASCADE)")
            .is_err()
    );
    Ok(())
}

#[test]
fn generated_columns_follow_dependencies_and_renames() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(unused STRING, x INT64 DEFAULT 8, z INT64 AS(y+1), y INT64 GENERATED ALWAYS AS(x+1) STORED, CHECK(z<=12))")?;
    let (_, result) = db.execute_returning_with(
        "INSERT t VALUES ('abc',DEFAULT),('def',9) THEN RETURN x,y,z",
        &[],
    )?;
    assert_eq!(
        result.unwrap().rows,
        [
            vec![Int(8), Int(9), Int(10)],
            vec![Int(9), Int(10), Int(11)]
        ]
    );
    let before = db.tables().to_vec();
    for sql in [
        "UPDATE t SET x=x+2 WHERE TRUE",
        "UPDATE t SET y=4 WHERE TRUE",
        "INSERT t(y) VALUES (1)",
        "ALTER TABLE t DROP COLUMN x",
        "ALTER TABLE t DROP COLUMN y",
        "ALTER TABLE t DROP COLUMN z",
        "ALTER TABLE t ALTER COLUMN y SET DEFAULT 3",
        "ALTER TABLE t ALTER COLUMN x SET DATA TYPE DOUBLE",
    ] {
        assert!(db.execute(sql).is_err(), "{sql}");
        assert_eq!(db.tables(), before);
    }
    db.execute("ALTER TABLE t DROP COLUMN unused")?;
    db.execute("ALTER TABLE t RENAME COLUMN x TO source_value")?;
    db.execute("ALTER TABLE t RENAME COLUMN y TO middle_value")?;
    let (_, result) = db.execute_returning_with(
        "UPDATE t SET source_value=source_value+1 WHERE TRUE THEN RETURN *",
        &[],
    )?;
    assert_eq!(
        result.unwrap().rows,
        [
            vec![Int(9), Int(11), Int(10)],
            vec![Int(10), Int(12), Int(11)]
        ]
    );
    assert!(
        db.transaction(|tx| tx.execute("UPDATE t SET z=5 WHERE TRUE"))
            .is_err()
    );
    Ok(())
}

#[test]
fn generated_keys_and_merge() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(n INT64,k INT64 AS(n*2) STORED, PRIMARY KEY(k))")?;
    db.execute("INSERT t SELECT 3")?;
    assert!(
        db.execute("INSERT t VALUES(3)")
            .unwrap_err()
            .contains("PRIMARY KEY")
    );
    db.execute("MERGE t USING (SELECT 3 AS a UNION ALL SELECT 5) s ON t.n=s.a WHEN MATCHED THEN UPDATE SET n=t.n+1 WHEN NOT MATCHED THEN INSERT (n) VALUES (s.a)")?;
    assert_eq!(
        db.query("SELECT * FROM t ORDER BY k")?.rows,
        [vec![Int(4), Int(8)], vec![Int(5), Int(10)]]
    );
    db.execute("CREATE TABLE x(a INT64,b INT64 AS(a+1) STORED VOLATILE)")?;
    db.execute("INSERT x(a) VALUES(4)")?;
    assert_eq!(db.query("SELECT b FROM x")?.rows, [vec![Int(5)]]);
    db.execute("ALTER TABLE t DROP PRIMARY KEY")?;
    db.execute("ALTER TABLE t DROP COLUMN k")?;
    db.execute("INSERT t VALUES (5)")?;
    Ok(())
}

#[test]
fn wide_catalog_projection_and_foreign_keys() -> ResultOf<()> {
    let mut tables: Vec<_> = (0..128)
        .map(|i| Table {
            name: format!("t{i}"),
            columns: vec![("id".into(), Type::Int64)],
            rows: vec![vec![Int(i)]],
        })
        .collect();
    let t = tables.last_mut().unwrap();
    for i in 1..129 {
        t.columns.push((format!("k{i}"), Type::Int64));
        t.rows[0].push(Int(i));
    }
    let mut db = Database::new(tables)?;
    assert_eq!(
        db.query("SELECT k128,k127,id FROM t127")?.rows,
        [vec![Int(128), Int(127), Int(127)]]
    );
    db.execute("ALTER TABLE t127 ADD COLUMN extra INT64")?;
    db.execute("CREATE TABLE child(x INT64, FOREIGN KEY(x) REFERENCES t127(k128))")?;
    db.execute("INSERT child VALUES (128)")?;
    assert!(
        db.execute("INSERT child VALUES (127)")
            .unwrap_err()
            .contains("FOREIGN KEY")
    );
    Ok(())
}
#[test]
fn wide_catalog_rejects_malformed_offsets() {
    for raw in [
        &[128][..],
        &[255, 255, 255, 255, 8],
        &[128, 128, 128, 128, 128, 0],
    ] {
        assert!(column_offsets(&encode(10, raw)).is_err());
    }
}

impl ColumnRule {
    fn fit(&self, v: &mut Value) -> ResultOf<()> {
        match (self.bounds, &*v) {
            (None, _) | (_, Null) => Ok(()),
            (Some(ColumnBounds::Length(n)), Text(s)) if s.chars().count() <= n => Ok(()),
            (Some(ColumnBounds::Length(n)), Bytes(b)) if b.len() <= n => Ok(()),
            (Some(ColumnBounds::Length(_)), _) => Err("column length exceeded".into()),
            (Some(ColumnBounds::Decimal(p, s)), Value::Numeric(_)) => {
                let rounded = decimal::eval("round", &[v.clone(), Int(s as i64)])?;
                let Value::Numeric(n) = &rounded else {
                    return Err("invalid decimal value".into());
                };
                let text = n.to_string();
                let integer = text
                    .trim_start_matches('-')
                    .split('.')
                    .next()
                    .unwrap_or("")
                    .trim_start_matches('0');
                if integer.len() > p.saturating_sub(s) {
                    return Err("column precision exceeded".into());
                }
                *v = rounded;
                Ok(())
            }
            _ => Err("invalid column parameter".into()),
        }
    }
}
impl Analyzer {
    pub(super) fn bounds(&mut self, params: &[u8], ty: Type) -> ResultOf<Option<ColumnBounds>> {
        if params.is_empty() || self.num("w_1566_6", params)? != 0 {
            return Ok(None);
        }
        // The guest has validated the modifiers. Decode its canonical type
        // parameters, including the explicit zero scale for NUMERIC(p).
        let spec = string(&self.read("w_1566_16", params)?)?;
        let spec = spec
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .ok_or("invalid column parameters")?;
        if spec == "MAX" {
            return Ok(None);
        }
        let parse = |s: &str| {
            s.trim()
                .parse::<usize>()
                .map_err(|_| "invalid type parameter")
        };
        Ok(Some(match ty {
            Type::String | Type::Bytes => ColumnBounds::Length(parse(spec)?),
            Type::Numeric | Type::BigNumeric => {
                let (p, s) = spec.split_once(',').ok_or("missing decimal scale")?;
                ColumnBounds::Decimal(parse(p)?, parse(s)?)
            }
            _ => return Err("unsupported parameterized type".into()),
        }))
    }
}

#[test]
fn schema_bounds_and_rounding() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(a STRING(2),b BYTES(2),n NUMERIC(4,2))")?;
    db.execute("INSERT t VALUES('λβ',b'xy',NUMERIC '1.235')")?;
    assert_eq!(
        db.query("SELECT CAST(n AS STRING) FROM t")?.rows,
        [vec![Text("1.24".into())]]
    );
    for q in [
        "UPDATE t SET a='abc' WHERE TRUE",
        "UPDATE t SET b=b'abc' WHERE TRUE",
        "UPDATE t SET n=NUMERIC '99.999' WHERE TRUE",
    ] {
        assert!(db.execute(q).is_err(), "{q}")
    }
    db.execute("ALTER TABLE t ALTER COLUMN a SET DATA TYPE STRING(5)")?;
    db.execute("UPDATE t SET a='abc' WHERE TRUE")?;
    Ok(())
}
#[test]
fn schema_generated_ctas_and_alter() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TABLE t(x INT64,y INT64 AS(x+1)) AS SELECT 1,100; ALTER TABLE t ADD COLUMN z INT64 AS(y*2); UPDATE t SET x=7 WHERE TRUE; SELECT x,y,z FROM t;")?;
    assert_eq!(r.rows, [vec![Int(7), Int(8), Int(16)]]);
    db.execute("ALTER TABLE t ALTER COLUMN z DROP GENERATED")?;
    db.execute("UPDATE t SET x=10 WHERE TRUE")?;
    assert_eq!(
        db.query("SELECT y,z FROM t")?.rows,
        [vec![Int(11), Int(16)]]
    );
    Ok(())
}

#[test]
fn identity_rollback_and_exhaustion() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE seq(id INT64 GENERATED ALWAYS AS IDENTITY(START WITH 3 INCREMENT BY 2 MAXVALUE 7), x INT64 NOT NULL)")?;
    db.execute("INSERT seq(x) VALUES (1),(2)")?;
    assert!(db.execute("INSERT seq(x) VALUES (NULL)").is_err());
    db.execute("UPDATE seq SET x=x+1 WHERE TRUE")?;
    db.execute("INSERT seq(x) VALUES (9)")?;
    assert!(db.execute("INSERT seq(x) VALUES (10)").is_err());
    assert_eq!(
        db.query("SELECT id,x FROM seq ORDER BY id")?.rows,
        [
            vec![Int(3), Int(2)],
            vec![Int(5), Int(3)],
            vec![Int(7), Int(9)]
        ]
    );
    Ok(())
}
#[test]
fn identity_cycle() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE seq(id INT64 AS IDENTITY(START WITH 2 INCREMENT BY -1 MAXVALUE 2 MINVALUE 1 CYCLE), x INT64)")?;
    db.execute("INSERT seq(x) SELECT x FROM UNNEST([1,2,3]) x")?;
    assert_eq!(
        db.query("SELECT id FROM seq ORDER BY x")?.rows,
        [vec![Int(2)], vec![Int(1)], vec![Int(2)]]
    );
    Ok(())
}

#[test]
fn identity_clone_and_copy() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE seq(x INT64,y STRING)")?;
    db.execute("INSERT seq VALUES (1,'a'),(2,'b')")?;
    db.execute("CREATE TABLE dup COPY seq")?;
    db.execute("CREATE TABLE snap CLONE seq WHERE x=2")?;
    db.execute("DELETE seq WHERE TRUE")?;
    assert_eq!(
        db.query("SELECT x FROM dup ORDER BY x")?.rows,
        [vec![Int(1)], vec![Int(2)]]
    );
    assert_eq!(
        db.query("SELECT y FROM snap")?.rows,
        [vec![Text("b".into())]]
    );
    Ok(())
}

#[test]
fn identity_clone_data() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(x INT64)")?;
    db.execute("CREATE TABLE src(x INT64)")?;
    db.execute("INSERT src VALUES (1),(2)")?;
    db.execute("CLONE DATA INTO t FROM src WHERE x=2")?;
    assert_eq!(db.query("SELECT x FROM t")?.rows, [vec![Int(2)]]);
    Ok(())
}

#[test]
fn identity_snapshot_cursor_and_keys() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute(
        "CREATE TABLE seq(id INT64 AS IDENTITY(), x INT64 NOT NULL, PRIMARY KEY(x) NOT ENFORCED)",
    )?;
    db.execute("INSERT seq(x) VALUES (7)")?;
    db.execute("CREATE TABLE snap COPY seq")?;
    db.execute("INSERT snap(x) VALUES (8)")?;
    db.execute("INSERT seq(x) VALUES (9)")?;
    assert!(db.execute("INSERT snap(x) VALUES(NULL)").is_err());
    assert_eq!(
        db.query("SELECT id FROM snap ORDER BY x")?.rows,
        db.query("SELECT id FROM seq ORDER BY x")?.rows
    );
    Ok(())
}

#[test]
fn generation_overrides() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute(
        "CREATE TABLE t(x INT64, y INT64 GENERATED BY DEFAULT AS (x+1) STORED, z INT64 AS (y*2))",
    )?;
    db.execute("INSERT t(x,y) VALUES (1,10),(2,DEFAULT),(3,NULL)")?;
    db.execute("INSERT t(x) SELECT 4")?;
    db.execute("UPDATE t SET x=10 WHERE x=1")?;
    assert_eq!(
        db.query("SELECT y,z FROM t ORDER BY x")?.rows,
        [
            vec![Int(3), Int(6)],
            vec![Null, Null],
            vec![Int(5), Int(10)],
            vec![Int(10), Int(20)]
        ]
    );
    Ok(())
}
#[test]
fn generation_volatile() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(x INT64, y STRING AS (GENERATE_UUID()) STORED VOLATILE)")?;
    db.execute("INSERT t(x) VALUES(1),(2)")?;
    let rows = db.query("SELECT y FROM t ORDER BY x")?.rows;
    assert_ne!(rows[0], rows[1]);
    db.execute("ALTER TABLE t ADD COLUMN extra INT64")?;
    assert_eq!(rows, db.query("SELECT y FROM t ORDER BY x")?.rows);
    db.execute("UPDATE t SET x=3 WHERE x=2")?;
    let next = db.query("SELECT y FROM t ORDER BY x")?.rows;
    assert_eq!(rows[0], next[0]);
    assert_ne!(rows[1], next[1]);
    Ok(())
}
#[test]
fn generation_identity_default() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(id INT64 GENERATED BY DEFAULT AS IDENTITY(START WITH 8),x INT64)")?;
    db.execute("INSERT t(id,x) VALUES(4,1),(DEFAULT,2)")?;
    db.execute("INSERT t(x) VALUES(3)")?;
    assert_eq!(
        db.query("SELECT id FROM t ORDER BY x")?.rows,
        [vec![Int(4)], vec![Int(8)], vec![Int(9)]]
    );
    Ok(())
}

#[test]
fn generation_update_and_merge() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(x INT64,y INT64 GENERATED BY DEFAULT AS (x+1) STORED)")?;
    db.execute("INSERT t(x,y) VALUES(1,90)")?;
    db.execute("UPDATE t SET x=2,y=DEFAULT WHERE TRUE")?;
    db.execute("MERGE t USING (SELECT 4 AS x) s ON t.x=s.x WHEN NOT MATCHED THEN INSERT (x,y) VALUES(s.x,DEFAULT)")?;
    assert_eq!(
        db.query("SELECT y FROM t ORDER BY x")?.rows,
        [vec![Int(3)], vec![Int(5)]]
    );
    Ok(())
}

#[test]
fn identity_alter_affects_future_rows() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(id INT64, x INT64)")?;
    db.execute("INSERT t VALUES(55,1)")?;
    db.execute("ALTER TABLE t ALTER COLUMN id SET GENERATED AS IDENTITY(START WITH 7)")?;
    db.execute("INSERT t(x) VALUES (2),(3)")?;
    assert!(db.execute("INSERT t(id,x) VALUES(9,4)").is_err());
    db.execute("ALTER TABLE t ALTER COLUMN id DROP GENERATED")?;
    db.execute("INSERT t(id,x) VALUES (20,4)")?;
    assert_eq!(
        db.query("SELECT id FROM t ORDER BY x")?.rows,
        [vec![Int(55)], vec![Int(7)], vec![Int(8)], vec![Int(20)]]
    );
    Ok(())
}

#[test]
fn identity_like_copies_schema_only() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute(
        "CREATE TABLE src(id INT64 AS IDENTITY(START WITH 42), x INT64 NOT NULL, y INT64 AS (x*2))",
    )?;
    db.execute("INSERT src(x) VALUES(1),(2)")?;
    db.execute("CREATE TABLE t LIKE src")?;
    assert!(db.query("SELECT * FROM t")?.rows.is_empty());
    assert!(db.execute("INSERT t(x) VALUES(NULL)").is_err());
    db.execute("INSERT t(x) VALUES(3)")?;
    assert_eq!(
        db.query("SELECT * FROM t")?.rows,
        [vec![Int(42), Int(3), Int(6)]]
    );
    Ok(())
}
