//! Mutations use the guest's resolved targets, expressions and column IDs.
//! Collect each change without touching the live table until evaluation succeeds.
use super::*;

#[path = "googlesql_conflict.rs"]
mod conflict;
#[path = "googlesql_constraints.rs"]
mod constraints;
#[path = "googlesql_nested.rs"]
mod nested;
#[path = "googlesql_routines.rs"]
mod routines;
#[path = "googlesql_schema.rs"]
mod schema;
#[path = "googlesql_script.rs"]
mod script;
use constraints::*;
use nested::Update;

type Rules = Vec<TableRules>;

fn enforce(table: &Table, rules: &[ColumnRule]) -> ResultOf<()> {
    if table.columns.len() != rules.len() {
        return Err("constraint metadata mismatch".into());
    }
    for (i, ((name, ty), rule)) in table.columns.iter().zip(rules).enumerate() {
        if let Some(value) = &rule.default
            && !ty.accepts(value)
        {
            return Err(format!("invalid DEFAULT for {}.{name}", table.name));
        }
        if rule.required && table.rows.iter().any(|row| row.get(i) == Some(&Null)) {
            return Err(format!("NOT NULL constraint failed: {}.{name}", table.name));
        }
    }
    Ok(())
}

impl ColumnRule {
    fn value(&self, db: &Execution<'_>) -> ResultOf<Value> {
        if let Some(id) = &self.identity {
            return id.issue();
        }
        if let Some(value) = &self.default {
            db.payload(value)?;
            Ok(value.as_ref().clone())
        } else {
            Ok(Null)
        }
    }
}

fn insert_template(
    rules: &[ColumnRule],
    provided: impl Iterator<Item = usize>,
    db: &Execution<'_>,
) -> ResultOf<Vec<Value>> {
    db.bytes(rules.len() * std::mem::size_of::<Value>())?;
    let mut present = vec![false; rules.len()];
    for i in provided {
        present[i] = true
    }
    rules
        .iter()
        .zip(present)
        .map(|(rule, set)| if set { Ok(Null) } else { rule.value(db) })
        .collect()
}

enum Change {
    Routine(String, u64, DefinitionKind),
    Catalog(Vec<Table>, usize),
    Data(usize, Table, usize),
}

impl Database {
    /// Execute one DDL or DML statement and return its affected row count.
    pub fn execute(&mut self, sql: &str) -> ResultOf<usize> {
        self.execute_with(sql, &[])
    }

    /// Parameter values use the same binding rules as SELECT.
    pub fn execute_with(&mut self, sql: &str, parameters: &[Parameter]) -> ResultOf<usize> {
        self.execute_returning_with(sql, parameters)
            .map(|(count, _)| count)
    }

    /// Execute a write and return its count and optional THEN RETURN projection.
    pub fn execute_returning_with(
        &mut self,
        sql: &str,
        parameters: &[Parameter],
    ) -> ResultOf<(usize, Option<ResultSet>)> {
        if let Some(outcome) = self.procedure_statement(sql, parameters)? {
            return Ok((0, outcome));
        }
        let mut returned = None;
        let mut rules = self.rules.clone();
        let a = &mut self.analyzer;
        let owner = a.analyze("w_0_2", sql, parameters)?;
        let result = a.read("w_615_9", &owner).and_then(|stmt| {
            let mut bindings = Row::default();
            for (i, p) in parameters.iter().enumerate() {
                bindings.insert(slot(i), p.value.clone());
            }
            a.change(
                &stmt,
                &Execution::new(&self.tables),
                &bindings,
                &mut rules,
                &mut returned,
            )
        });
        a.ctes.clear();
        a.read("w_615_12", &owner)?;
        match result? {
            Change::Routine(name, action, kind) => {
                self.change_routine(name, action, sql, kind)?;
                Ok((0, None))
            }
            Change::Catalog(mut tables, count) => {
                let layout_db = Execution::new(&self.tables);
                for (rule, table) in rules.iter().zip(&mut tables) {
                    rule.arrange(table, &layout_db)?
                }
                if tables.len() != rules.len() {
                    return Err("catalog metadata mismatch".into());
                }
                let next = Self::from_catalog(tables, rules, self.routines.clone())?;
                check_catalog(&next.tables, &next.rules, None)?;
                *self = next;
                Ok((count, returned))
            }
            Change::Data(i, mut table, count) => {
                rules[i].arrange(&mut table, &Execution::new(&self.tables))?;
                validate(std::slice::from_ref(&table))?;
                check_catalog(&self.tables, &rules, Some((i, &table)))?;
                self.tables[i] = table;
                self.rules = rules;
                Ok((count, returned))
            }
        }
    }

    /// Run a transaction on a private snapshot. Only an Ok return commits.
    pub fn transaction<T>(&mut self, f: impl FnOnce(&mut Self) -> ResultOf<T>) -> ResultOf<T> {
        let mut staged = Self::from_catalog(
            self.tables.clone(),
            self.rules.clone(),
            self.routines.clone(),
        )?;
        let result = f(&mut staged)?;
        *self = staged;
        Ok(result)
    }

    /// Inspect committed schemas and rows without exposing mutable storage.
    pub fn tables(&self) -> &[Table] {
        &self.tables
    }
}

fn index(table: &Table, name: &str) -> ResultOf<usize> {
    table
        .columns
        .iter()
        .position(|(n, _)| n.eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("unknown column {name}"))
}

impl Analyzer {
    fn reject_clauses(&mut self, stmt: &[u8], methods: &[&str]) -> ResultOf<()> {
        for method in methods {
            if !self.read(method, stmt)?.is_empty() {
                return Err("unsupported statement clause".into());
            }
        }
        Ok(())
    }
    fn single_name(&mut self, method: &str, s: &[u8]) -> ResultOf<String> {
        let path = self.read(method, s)?;
        if !take_field(10, &path)?.1.is_empty() {
            return Err("expected a single table name".into());
        }
        string(&path)
    }
    pub(super) fn declared_type(&mut self, ty: &[u8]) -> ResultOf<Type> {
        self.catalog_field(ty, 0)
    }
    fn select_rows(
        &mut self,
        node: &[u8],
        cols: &[Column],
        db: &Execution<'_>,
        outer: &Row,
    ) -> ResultOf<Vec<Vec<Value>>> {
        self.scan(node)?
            .rows(db, outer)?
            .into_iter()
            .map(|row| {
                cols.iter()
                    .map(|id| {
                        let value = lookup(&row, *id)?;
                        db.payload(&value)?;
                        Ok(value)
                    })
                    .collect()
            })
            .collect()
    }
    fn create_table(
        &mut self,
        s: &[u8],
        ctas: bool,
        rules: &mut Rules,
        db: &Execution<'_>,
        outer: &Row,
    ) -> ResultOf<Change> {
        if !matches!(self.num("w_993_8", s)?, 1 | 4) {
            return Err("unsupported table scope".into());
        }
        self.reject_clauses(s, &["w_1002_17", "w_1002_23", "w_1002_24", "w_1002_35"])?;
        let keys = if ctas {
            ["w_996_19", "w_996_11"]
        } else {
            ["w_1001_20", "w_1001_12"]
        };
        let mut layout = vec![];
        for method in keys {
            for item in self.list(method, s)? {
                layout.push(self.formula(&item)?)
            }
        }
        let name = self.single_name("w_993_11", s)?;
        let existing = db
            .tables
            .iter()
            .position(|t| t.name.eq_ignore_ascii_case(&name));
        match (self.num("w_993_6", s)?, existing) {
            (1, Some(_)) => return Err(format!("table {name} already exists")),
            (3, Some(_)) => return Ok(Change::Catalog(db.tables.to_vec(), 0)),
            (1..=3, _) => {}
            _ => return Err("unsupported CREATE mode".into()),
        }
        let mut columns = vec![];
        let mut checks = vec![];
        for c in self.list("w_1002_19", s)? {
            let (field, mut rule) = self.definition(&c, db)?;
            rule.id = Some(self.column("w_920_11", &c)?);
            columns.push(field);
            checks.push(rule);
        }
        let mut inherited = None;
        let like = self.read("w_1002_32", s)?;
        if !like.is_empty() {
            let handle = take_field(10, &like)?.0;
            let index = self
                .tables
                .iter()
                .position(|v| v == handle)
                .ok_or("unknown LIKE source")?;
            columns = db.tables[index].columns.clone();
            let mut schema = rules[index].clone();
            // A LIKE target has an independent sequence and no source rows.
            for col in &mut schema.columns {
                if let Some(id) = &mut col.identity {
                    id.next.set(Some(id.start))
                }
            }
            inherited = Some(schema);
        }
        let rows = if ctas {
            let src = self.read("w_996_23", s)?;
            let ids = self
                .list("w_996_15", s)?
                .iter()
                .map(|c| self.column("w_1307_6", c))
                .collect::<ResultOf<Vec<_>>>()?;
            self.select_rows(&src, &ids, db, outer)?
        } else {
            let mut rows = vec![];
            for method in ["w_1001_10", "w_1001_16"] {
                let scan = self.read(method, s)?;
                if scan.is_empty() {
                    continue;
                }
                let source = self.scan(&scan)?;
                let mut input = &source;
                while let Op::Filter(child, _) = &input.op {
                    input = child;
                }
                let Op::Table(index, _) = &input.op else {
                    return Err("expected a base table for CLONE or COPY".into());
                };
                if columns.is_empty() {
                    columns = db.tables[*index].columns.clone();
                    inherited = Some(rules[*index].clone());
                }
                let ids = self.ids("w_1375_13", &scan)?;
                rows = self.select_rows(&scan, &ids, db, outer)?;
            }
            rows
        };
        let count = rows.len();
        let mut tables = db.tables.to_vec();
        let mut t = Table {
            name,
            columns,
            rows,
        };
        let copy = inherited.is_some();
        let mut checks = inherited.unwrap_or(TableRules {
            layout,
            value_table: self.num("w_1002_30", s)? != 0,
            columns: checks,
            ..Default::default()
        });
        checks.plan()?;
        if !copy {
            for row in &mut t.rows {
                for (rule, value) in checks.columns.iter().zip(row.iter_mut()) {
                    if let Some(id) = &rule.identity {
                        *value = id.issue()?
                    }
                }
                checks.generate(row, db)?;
            }
        }
        let pk = self.read("w_1002_39", s)?;
        if !pk.is_empty() {
            checks.add(self.key(&pk, db)?, false)?;
        }
        for fk in self.list("w_1002_26", s)? {
            checks.add(self.key(&fk, db)?, false)?;
        }
        for ck in self.list("w_1002_13", s)? {
            checks.add(self.check(&ck)?, false)?;
        }
        if let Some(i) = existing {
            rules[i] = checks;
            tables[i] = t
        } else {
            rules.push(checks);
            tables.push(t)
        }
        Ok(Change::Catalog(tables, count))
    }
    fn insert_rows(
        &mut self,
        s: &[u8],
        table: &Table,
        plan: &TableRules,
        db: &Execution<'_>,
        outer: &Row,
    ) -> ResultOf<Vec<Vec<Value>>> {
        let rules = &plan.columns;
        self.reject_clauses(s, &["w_1241_32", "w_1241_102"])?;
        let mut targets = vec![];
        for c in self.list("w_1241_28", s)? {
            targets.push(index(table, &string(&self.read("w_915_9", &c)?)?)?);
        }
        let query = self.read("w_1241_51", s)?;
        let mut defaults = BTreeSet::new();
        let values = if query.is_empty() {
            let mut rows = vec![];
            for item in self.list("w_1241_79", s)? {
                db.rows(1)?;
                let mut row = vec![];
                for val in self.list("w_1237_13", &item)? {
                    let expr = self.read("w_1015_12", &val)?;
                    let col = *targets.get(row.len()).ok_or("INSERT width mismatch")?;
                    if rules[col].by_default && self.num("w_1293_23", &expr)? == 61 {
                        defaults.insert((rows.len(), col));
                        row.push(rules[col].value(db)?)
                    } else {
                        row.push(self.dml_value(&expr, &rules[col])?.eval(outer, db)?);
                    }
                }
                rows.push(row);
            }
            rows
        } else {
            let cols = self.ids("w_1241_52", s)?;
            self.select_rows(&query, &cols, db, outer)?
        };
        values
            .into_iter()
            .enumerate()
            .map(|(n, values)| {
                if values.len() != targets.len() {
                    return Err("INSERT width mismatch".into());
                }
                let mut row = insert_template(rules, targets.iter().copied(), db)?;
                for (&col, value) in targets.iter().zip(values) {
                    row[col] = value
                }
                plan.generate_for(&mut row, db, |i, r| {
                    !r.by_default || !targets.contains(&i) || defaults.contains(&(n, i))
                })?;
                Ok(row)
            })
            .collect()
    }
    fn change(
        &mut self,
        s: &[u8],
        db: &Execution<'_>,
        outer: &Row,
        rules: &mut Rules,
        returned: &mut Option<ResultSet>,
    ) -> ResultOf<Change> {
        let kind = self.num("w_1293_23", s)?;
        let getter = match kind {
            178 => "w_911_16",
            176 => {
                return Ok(Change::Routine(
                    self.single_name("w_1057_9", s)?,
                    4 + self.num("w_1057_6", s)?,
                    DefinitionKind::TableFunction,
                ));
            }
            42 | 77 | 89 | 224 => {
                return Ok(Change::Routine(
                    self.single_name("w_993_11", s)?,
                    self.num("w_993_6", s)?,
                    match kind {
                        224 => DefinitionKind::Graph,
                        42 => DefinitionKind::View,
                        89 => DefinitionKind::TableFunction,
                        _ => DefinitionKind::Function,
                    },
                ));
            }
            81 => {
                self.reject_clauses(s, &["w_1037_9", "w_1037_27"])?;
                return Ok(Change::Routine(
                    self.single_name("w_1037_14", s)?,
                    4 + self.num("w_1037_11", s)?,
                    DefinitionKind::Function,
                ));
            }
            116 => return self.alter(s, db, rules),
            102 => return self.merge(s, db, outer, rules),
            91 | 41 => return self.create_table(s, kind == 41, rules, db, outer),
            51 => {
                let ty = string(&self.read("w_1051_17", s)?)?;
                if ty.eq_ignore_ascii_case("property graph") {
                    return Ok(Change::Routine(
                        self.single_name("w_1051_11", s)?,
                        4 + self.num("w_1051_8", s)?,
                        DefinitionKind::Graph,
                    ));
                }
                if ty.eq_ignore_ascii_case("view") && self.num("w_1051_6", s)? == 1 {
                    return Ok(Change::Routine(
                        self.single_name("w_1051_11", s)?,
                        4 + self.num("w_1051_8", s)?,
                        DefinitionKind::View,
                    ));
                }
                if !ty.eq_ignore_ascii_case("table") || self.num("w_1051_6", s)? != 1 {
                    return Err("expected DROP TABLE".into());
                }
                let name = self.single_name("w_1051_11", s)?;
                let mut tables = db.tables.to_vec();
                if let Some(i) = tables
                    .iter()
                    .position(|t| t.name.eq_ignore_ascii_case(&name))
                {
                    tables.remove(i);
                    rules.remove(i);
                }
                if tables.len() == db.tables.len() && self.num("w_1051_8", s)? == 0 {
                    return Err(format!("unknown table {name}"));
                }
                return Ok(Change::Catalog(tables, 0));
            }
            64 => "w_1241_100",
            65 => "w_1023_38",
            67 => {
                self.reject_clauses(s, &["w_1447_58"])?;
                "w_1447_56"
            }
            134 => {
                self.reject_clauses(s, &["w_1425_16"])?;
                "w_1425_14"
            }
            _ => {
                return Err(format!(
                    "expected supported DDL or DML statement, got {kind}"
                ));
            }
        };
        let scan = self.input(getter, s)?;
        let Op::Table(i, ref cols) = scan.op else {
            return Err("expected target table".into());
        };
        let original = &db.tables[i];
        let mut table = Table {
            name: original.name.clone(),
            columns: original.columns.clone(),
            rows: vec![],
        };
        if kind == 178 {
            let source = self.read("w_911_8", s)?;
            let ids = self.ids("w_1375_13", &source)?;
            let mut rows = self.select_rows(&source, &ids, db, outer)?;
            let n = rows.len();
            for row in &mut rows {
                rules[i].generate(row, db)?;
            }
            table.rows = original.rows.clone();
            table.rows.extend(rows);
            return Ok(Change::Data(i, table, n));
        }
        if kind == 134 {
            return Ok(Change::Data(i, table, original.rows.len()));
        }
        let (method, action) = match kind {
            64 => ("w_1241_77", "INSERT"),
            65 => ("w_1023_28", "DELETE"),
            _ => ("w_1447_42", "UPDATE"),
        };
        let ret = self.read(method, s)?;
        let mut projection = if ret.is_empty() {
            None
        } else {
            let holder = self.read("w_1361_8", &ret)?;
            let action = if holder.is_empty() {
                None
            } else {
                Some(self.column("w_922_6", &holder)?)
            };
            let mut result = ResultSet {
                columns: vec![],
                rows: vec![],
            };
            let mut ids = vec![];
            for col in self.list("w_1361_18", &ret)? {
                result.columns.push(string(&self.read("w_1307_8", &col)?)?);
                ids.push(self.column("w_1307_6", &col)?);
            }
            let expressions = self.expressions("w_1361_12", &ret)?;
            Some((action, expressions, ids, returned.insert(result)))
        };
        let mut emit = |values: &[Value], verb: &str, source: &Row| -> ResultOf<()> {
            let Some((action, expressions, ids, result)) = &mut projection else {
                return Ok(());
            };
            let mut row = source.clone();
            for (&id, &col) in scan.ids.iter().zip(cols) {
                row.insert(id, values[col].clone())
            }
            if let Some(id) = action {
                row.insert(*id, Text(verb.into()))
            }
            for (id, expr) in expressions {
                let value = expr.eval(&row, db)?;
                row.insert(*id, value);
            }
            db.bytes(ids.len() * std::mem::size_of::<Value>())?;
            let mut output = Vec::with_capacity(ids.len());
            for id in ids {
                let value = lookup(&row, *id)?;
                db.payload(&value)?;
                output.push(value);
            }
            result.rows.push(output);
            Ok(())
        };
        if kind == 64 {
            let mut conflict = self.conflict(s, &scan, original, &rules[i], db)?;
            let rows = self.insert_rows(s, original, &rules[i], db, outer)?;
            let mut n = 0;
            table.rows = original.rows.clone();
            for row in rows {
                if let Some(plan) = &mut conflict {
                    let Some((pos, verb)) = plan.apply(&mut table, row, &rules[i], outer, db)?
                    else {
                        continue;
                    };
                    emit(&table.rows[pos], verb, outer)?;
                } else {
                    emit(&row, action, outer)?;
                    table.rows.push(row);
                }
                if table.rows.len() > 1_000_000 {
                    return Err("table row limit exceeded".into());
                }
                n += 1;
            }
            self.assert_rows("w_1241_18", s)?.check(n, outer, db)?;
            return Ok(Change::Data(i, table, n));
        }
        let where_node = self.read(if kind == 67 { "w_1447_70" } else { "w_1023_44" }, s)?;
        let predicate = self.expr(&where_node)?;
        let updates = if kind == 67 {
            let items = self.list("w_1447_66", s)?;
            self.assignments(items, original, &rules[i].columns)?
        } else {
            vec![]
        };
        let mut source = None;
        let mut rhs = vec![];
        {
            let node = self.read(if kind == 67 { "w_1447_20" } else { "w_1023_42" }, s)?;
            if !node.is_empty() {
                let input = self.scan(&node)?;
                rhs = input.rows(db, outer)?;
                source = Some(input);
            }
        }
        let matches = source
            .as_ref()
            .map(|input| MatchIndex::new(&predicate, &scan, input, &rhs));
        db.rows(original.rows.len())?;
        let mut count = 0;
        for input in &original.rows {
            let mut row = outer.clone();
            for (&id, &col) in scan.ids.iter().zip(cols) {
                row.insert(id, input[col].clone())
            }
            let matched = if let Some(index) = &matches {
                let candidates = index.candidates(&row);
                db.work(candidates.len())?;
                let mut found = None;
                for &j in candidates {
                    let mut joined = row.clone();
                    joined.0.extend(rhs[j].0.clone());
                    if index.key.is_some() || predicate.eval(&joined, db)? == Bool(true) {
                        if found.is_some() {
                            return Err("multiple source rows match one UPDATE target".into());
                        }
                        found = Some(joined);
                        // DELETE USING is a semijoin. Further matching source rows
                        // cannot cause a second deletion or a second RETURN row.
                        if kind == 65 {
                            break;
                        }
                    }
                }
                found
            } else {
                (predicate.eval(&row, db)? == Bool(true)).then_some(row)
            };
            if let Some(row) = matched {
                count += 1;
                if kind == 65 {
                    emit(input, action, &row)?;
                    continue;
                }
                let mut output = input.clone();
                for (col, expr) in &updates {
                    expr.apply(&mut output[*col], &row, db)?
                }
                rules[i].updated(&mut output, db, &updates)?;
                emit(&output, action, &row)?;
                table.rows.push(output);
            } else {
                table.rows.push(input.clone())
            }
        }
        self.assert_rows(if kind == 65 { "w_1023_11" } else { "w_1447_14" }, s)?
            .check(count, outer, db)?;
        Ok(Change::Data(i, table, count))
    }
}

// Equality joins share the same snapshot index for MERGE, DELETE USING and UPDATE FROM.
struct MatchIndex<'a> {
    key: Option<Column>,
    keys: BTreeMap<&'a Value, Vec<usize>>,
    all: Vec<usize>,
}
impl<'a> MatchIndex<'a> {
    fn new(on: &Expr, target: &Scan, source: &Scan, rhs: &'a [Row]) -> Self {
        let mut keys = BTreeMap::<&Value, Vec<usize>>::new();
        let mut all = vec![];
        let pair = equality_keys(on, target, source)
            .filter(|(_, key)| !rhs.iter().any(|r| matches!(r[key], Struct(_))));
        if let Some((_, key)) = pair {
            for (j, r) in rhs.iter().enumerate() {
                if r[&key] != Null {
                    keys.entry(&r[&key]).or_default().push(j)
                }
            }
        } else {
            all.extend(0..rhs.len())
        }

        Self {
            key: pair.map(|(key, _)| key),
            keys,
            all,
        }
    }
    fn candidates(&self, left: &Row) -> &[usize] {
        if let Some(key) = self.key {
            self.keys.get(&left[&key]).map_or(&[], Vec::as_slice)
        } else {
            &self.all
        }
    }
}

enum MergeAction {
    Update(Vec<(usize, Update)>),
    Delete,
    Insert(Vec<(usize, Expr)>),
}

struct Clause {
    kind: u64,
    condition: Option<Expr>,
    action: MergeAction,
}

// The analyzer guarantees clause order and disjoint name scopes.
fn choose<'a>(
    clauses: &'a [Clause],
    kind: u64,
    row: &Row,
    db: &Execution<'_>,
) -> ResultOf<Option<&'a MergeAction>> {
    for clause in clauses {
        if clause.kind != kind {
            continue;
        }
        if let Some(test) = &clause.condition
            && test.eval(row, db)? != Bool(true)
        {
            continue;
        }
        return Ok(Some(&clause.action));
    }
    Ok(None)
}

impl Analyzer {
    fn dml_value(&mut self, expr: &Handle, rule: &ColumnRule) -> ResultOf<Expr> {
        if self.num("w_1293_23", expr)? == 61 {
            Ok(Expr::Literal(
                rule.default.as_deref().cloned().unwrap_or(Null),
            ))
        } else {
            self.expr(expr)
        }
    }
    fn default_value(&mut self, def: &Handle, db: &Execution<'_>) -> ResultOf<Rc<Value>> {
        let node = self.read("w_918_8", def)?;
        // The executor admits deterministic scalar expressions only.
        let value = self.expr(&node)?.eval(&Row::default(), db)?;
        Ok(Rc::new(value))
    }
    fn configure_generation(
        &mut self,
        rule: &mut ColumnRule,
        ty: Type,
        generated: &[u8],
    ) -> ResultOf<()> {
        if !generated.is_empty() {
            rule.by_default = self.num("w_1115_10", generated)? == 2;
            let id = self.read("w_1115_12", generated)?;
            if !id.is_empty() {
                let mut number = |method: &str| -> ResultOf<i128> {
                    let h = self.read(method, &id)?;
                    Ok(match self.literal(h)? {
                        Int(n) => n.into(),
                        Int32(n) => n.into(),
                        Uint64(n) => n.into(),
                        Uint32(n) => n.into(),
                        _ => return Err("expected integer identity bound".into()),
                    })
                };
                let start = number("w_1227_20")?;
                let min = number("w_1227_11")?;
                let max = number("w_1227_9")?;
                let step = number("w_1227_7")?;
                if step == 0 || !(min..=max).contains(&start) {
                    return Err("invalid identity sequence".into());
                }
                let cycle = self.num("w_1227_5", &id)? != 0;
                rule.identity = Some(Box::new(Identity {
                    next: Cell::new(Some(start)),
                    start,
                    step,
                    min,
                    max,
                    cycle,
                    ty,
                }));
            } else {
                rule.volatile = self.num("w_1115_22", generated)? == 3;
                let expr = self.read("w_1115_8", generated)?;
                rule.generated = Some(self.formula(&expr)?);
            }
        }
        Ok(())
    }
    fn definition(
        &mut self,
        c: &[u8],
        db: &Execution<'_>,
    ) -> ResultOf<((String, Type), ColumnRule)> {
        self.reject_clauses(c, &["w_920_17"])?;
        let name = string(&self.read("w_920_19", c)?)?;
        let ty = self.read("w_920_33", c)?;
        let ty = self.declared_type(&ty)?;
        let mut rule = ColumnRule::default();
        let generated = self.read("w_920_15", c)?;
        self.configure_generation(&mut rule, ty, &generated)?;
        let annotations = self.read("w_920_9", c)?;
        if !annotations.is_empty() {
            self.reject_clauses(&annotations, &["w_916_11", "w_916_15", "w_916_21"])?;
            let params = self.read("w_916_33", &annotations)?;
            rule.bounds = self.bounds(&params, ty)?;
            rule.required = self.num("w_916_19", &annotations)? != 0;
        }
        let def = self.read("w_920_13", c)?;
        if !def.is_empty() {
            rule.default = Some(self.default_value(&def, db)?)
        }
        Ok(((name, ty), rule))
    }
    fn alter(&mut self, s: &[u8], db: &Execution<'_>, rules: &mut Rules) -> ResultOf<Change> {
        let name = self.single_name("w_847_17", s)?;
        let mut tables = db.tables.to_vec();
        let Some(i) = tables
            .iter()
            .position(|t| t.name.eq_ignore_ascii_case(&name))
        else {
            if self.num("w_847_14", s)? != 0 {
                return Ok(Change::Catalog(tables, 0));
            }
            return Err(format!("unknown table {name}"));
        };
        let table = &mut tables[i];
        db.rows(table.rows.len())?;
        let mut added = BTreeSet::new();
        for action in self.list("w_847_10", s)? {
            let kind = self.num("w_1293_23", &action)?;
            db.work(table.rows.len())?;
            let checks = &mut rules[i].columns;
            match kind {
                164 => {
                    let node = self.read("w_789_8", &action)?;
                    rules[i].add(self.key(&node, db)?, self.num("w_789_10", &action)? != 0)?;
                }
                165 => {
                    let name = string(&self.read("w_1035_7", &action)?)?;
                    rules[i].remove(Some(&name), self.num("w_1035_5", &action)? != 0)?;
                }
                185 => rules[i].remove(None, self.num("w_1043_5", &action)? != 0)?,
                132 => {
                    let c = self.read("w_785_8", &action)?;
                    // An ALTER analysis assigns fresh IDs. Bind its resolved
                    // column references to the existing dependency graph by name.
                    let mut next = checks.iter().filter_map(|r| r.id).max().unwrap_or(0) + 1;
                    for ((column, _), check) in table.columns.iter().zip(checks.iter_mut()) {
                        let id = *check.id.get_or_insert_with(|| {
                            let id = next;
                            next += 1;
                            id
                        });
                        self.formula_columns.insert(column.to_ascii_lowercase(), id);
                    }
                    let definition = self.definition(&c, db);
                    self.formula_columns.clear();
                    let (field, mut rule) = definition?;
                    rule.id = Some(next);
                    if index(table, &field.0).is_ok() {
                        if self.num("w_785_10", &action)? != 0 {
                            continue;
                        }
                        return Err(format!("duplicate column {}", field.0));
                    }
                    db.bytes(
                        table
                            .rows
                            .len()
                            .saturating_mul(std::mem::size_of::<Value>()),
                    )?;
                    table.columns.push(field);
                    for row in &mut table.rows {
                        row.push(rule.value(db)?)
                    }
                    added.insert(rule.id);
                    checks.push(rule);
                }
                139 => {
                    let new = self.single_name("w_1353_7", &action)?;
                    rename(rules, i, &table.name, None, &new);
                    table.name = new;
                }
                133 | 186 | 182 | 179 | 199 | 200 | 244 | 305 => {
                    let (col, if_exists) = match kind {
                        133 => ("w_1033_7", "w_1033_5"),
                        186 => ("w_1349_7", "w_1349_5"),
                        _ => ("w_815_5", "w_815_7"),
                    };
                    let column = string(&self.read(col, &action)?)?;
                    let pos = match index(table, &column) {
                        Ok(i) => i,
                        Err(_) if self.num(if_exists, &action)? != 0 => continue,
                        Err(e) => return Err(e),
                    };
                    if matches!(kind, 133 | 182) && rules[i].depends_on(pos) {
                        return Err("column used by a CHECK or generated expression".into());
                    }
                    let checks = &mut rules[i].columns;
                    if matches!(kind, 182 | 199 | 200)
                        && (checks[pos].generated.is_some() || checks[pos].identity.is_some())
                    {
                        return Err("cannot set the type or default of a generated column".into());
                    }
                    if kind == 305 {
                        let info = self.read("w_829_8", &action)?;
                        let rule = &mut checks[pos];
                        if rule.generated.is_some()
                            || rule.identity.is_some()
                            || rule.default.is_some()
                        {
                            return Err("drop existing default or generator first".into());
                        }
                        self.configure_generation(rule, table.columns[pos].1, &info)?;
                        if rule.identity.is_none() {
                            return Err("SET GENERATED requires IDENTITY".into());
                        }
                    } else if kind == 244 {
                        checks[pos].by_default = false;
                        checks[pos].volatile = false;
                        if checks[pos].generated.take().is_none()
                            && checks[pos].identity.take().is_none()
                        {
                            return Err("column is not generated".into());
                        }
                    } else if kind == 179 {
                        checks[pos].required = false;
                    } else if kind == 199 {
                        let def = self.read("w_827_8", &action)?;
                        checks[pos].default = Some(self.default_value(&def, db)?);
                    } else if kind == 200 {
                        checks[pos].default = None;
                    } else if kind == 133 {
                        checks.remove(pos);
                        rules[i].plan()?;
                        table.columns.remove(pos);
                        for row in &mut table.rows {
                            row.remove(pos);
                        }
                    } else if kind == 186 {
                        let new_name = string(&self.read("w_1349_9", &action)?)?;
                        if index(table, &new_name).is_ok_and(|i| i != pos) {
                            return Err(format!("duplicate column {new_name}"));
                        }
                        rename(
                            rules,
                            i,
                            &table.name,
                            Some(&table.columns[pos].0),
                            &new_name,
                        );
                        table.columns[pos].0 = new_name;
                    } else {
                        let annotations = self.read("w_825_14", &action)?;
                        if !annotations.is_empty() {
                            self.reject_clauses(
                                &annotations,
                                &["w_916_11", "w_916_15", "w_916_21"],
                            )?;
                        }
                        let params = self.read("w_825_17", &action)?;

                        let ty = self.read("w_825_16", &action)?;
                        let ty = self.declared_type(&ty)?;
                        checks[pos].bounds = self.bounds(&params, ty)?;
                        if table.columns[pos].1 == ty {
                            continue;
                        }
                        if !matches!(
                            (table.columns[pos].1, ty),
                            (Type::Int64, Type::Double | Type::Numeric | Type::BigNumeric)
                                | (Type::Numeric, Type::BigNumeric | Type::Double)
                                | (Type::BigNumeric, Type::Double)
                        ) {
                            return Err("unsupported column type change".into());
                        }
                        for row in &mut table.rows {
                            row[pos] = cast(row[pos].clone(), ty)?;
                        }
                        if let Some(v) = checks[pos].default.take() {
                            checks[pos].default = Some(Rc::new(cast(v.as_ref().clone(), ty)?));
                        }
                        table.columns[pos].1 = ty;
                    }
                }
                _ => return Err(format!("unsupported ALTER TABLE action {kind}")),
            }
        }
        rules[i].plan()?;
        for row in &mut tables[i].rows {
            rules[i].generate_for(row, db, |_, r| {
                added.contains(&r.id) || (!r.volatile && !r.by_default)
            })?;
        }
        Ok(Change::Catalog(tables, 0))
    }

    fn clauses(&mut self, s: &[u8], table: &Table, rules: &[ColumnRule]) -> ResultOf<Vec<Clause>> {
        let mut clauses = vec![];
        for c in self.list("w_1283_33", s)? {
            let kind = self.num("w_1285_20", &c)?;
            let expr = self.read("w_1285_18", &c)?;
            let condition = if expr.is_empty() {
                None
            } else {
                Some(self.expr(&expr)?)
            };
            let action = match (kind, self.num("w_1285_8", &c)?) {
                (1 | 2, 3) => MergeAction::Delete,
                (1 | 2, 2) => {
                    let items = self.list("w_1285_35", &c)?;
                    MergeAction::Update(self.assignments(items, table, rules)?)
                }
                (3, 1) => {
                    let cols = self.list("w_1285_12", &c)?;
                    let item = self.read("w_1285_16", &c)?;
                    let values = self.list("w_1237_13", &item)?;
                    if cols.len() != values.len() {
                        return Err("MERGE insert width mismatch".into());
                    }
                    let mut pairs = vec![];
                    for (col, val) in cols.iter().zip(values) {
                        let name = string(&self.read("w_915_9", col)?)?;
                        let expr = self.read("w_1015_12", &val)?;
                        let pos = index(table, &name)?;
                        if !rules[pos].by_default || self.num("w_1293_23", &expr)? != 61 {
                            pairs.push((pos, self.dml_value(&expr, &rules[pos])?));
                        }
                    }
                    MergeAction::Insert(pairs)
                }
                _ => return Err("unsupported MERGE clause".into()),
            };
            clauses.push(Clause {
                kind,
                condition,
                action,
            });
        }
        Ok(clauses)
    }

    fn merge(
        &mut self,
        s: &[u8],
        db: &Execution<'_>,
        outer: &Row,
        rules: &Rules,
    ) -> ResultOf<Change> {
        let target = self.input("w_1283_31", s)?;
        let Op::Table(i, _) = target.op else {
            return Err("expected MERGE target table".into());
        };
        let table = &db.tables[i];
        let source = self.input("w_1283_14", s)?;
        let cond = self.read("w_1283_16", s)?;
        let on = self.expr(&cond)?;
        let clauses = self.clauses(s, table, &rules[i].columns)?;
        // Materialize both sides before writing. Inserted rows never
        // participate in matching, even in a self-merge.
        let rhs = source.rows(db, outer)?;
        let mut matched = vec![false; rhs.len()];
        let index = MatchIndex::new(&on, &target, &source, &rhs);
        let mut result = Table {
            name: table.name.clone(),
            columns: table.columns.clone(),
            rows: vec![],
        };
        let mut count = 0;
        for (input, left) in table.rows.iter().zip(target.rows(db, outer)?) {
            let candidates = index.candidates(&left);
            db.work(candidates.len())?;
            let mut hits = 0;
            let mut write = None;
            for &j in candidates {
                let mut row = left.clone();
                row.0.extend(rhs[j].0.clone());
                if index.key.is_none() && on.eval(&row, db)? != Bool(true) {
                    continue;
                }
                matched[j] = true;
                hits += 1;
                if let Some(action) = choose(&clauses, 1, &row, db)? {
                    write = Some((action, row))
                }
                if hits > 1 && write.is_some() {
                    return Err("multiple source rows match one MERGE target".into());
                }
            }
            if hits == 0
                && let Some(action) = choose(&clauses, 2, &left, db)?
            {
                write = Some((action, left))
            }
            let mut output = input.clone();
            if let Some((action, row)) = write {
                count += 1;
                match action {
                    MergeAction::Delete => continue,
                    MergeAction::Update(items) => {
                        for (pos, expr) in items {
                            expr.apply(&mut output[*pos], &row, db)?
                        }
                        rules[i].updated(&mut output, db, items)?;
                    }
                    _ => return Err("invalid matched action".into()),
                }
            }
            result.rows.push(output);
        }
        for (row, hit) in rhs.iter().zip(matched) {
            if hit {
                continue;
            }
            if let Some(MergeAction::Insert(items)) = choose(&clauses, 3, row, db)? {
                if result.rows.len() >= 1_000_000 {
                    return Err("table row limit exceeded".into());
                }
                let mut output =
                    insert_template(&rules[i].columns, items.iter().map(|(col, _)| *col), db)?;
                for (pos, expr) in items {
                    output[*pos] = expr.eval(row, db)?
                }
                rules[i].generate_for(&mut output, db, |i, r| {
                    !r.by_default || !items.iter().any(|(col, _)| *col == i)
                })?;
                result.rows.push(output);
                count += 1;
            }
        }
        Ok(Change::Data(i, result, count))
    }
}

#[test]
fn schema_changes_and_query_inserts() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    assert_eq!(
        db.execute("CREATE TABLE events(id INT64, label STRING, vals ARRAY<INT64>)")?,
        0
    );
    assert!(db.execute("CREATE TABLE events(x INT64)").is_err());
    db.execute("CREATE TABLE IF NOT EXISTS Events(x INT64)")?;
    assert_eq!(
        db.execute("INSERT events (label,id) VALUES ('a',1),('b',2)")?,
        2
    );
    assert_eq!(db.execute("INSERT INTO events VALUES (3,'c',[8,9])")?, 1);
    assert_eq!(
        db.query("SELECT id,vals FROM events ORDER BY id")?.rows,
        [
            vec![Int(1), Null],
            vec![Int(2), Null],
            vec![Int(3), Array(vec![Int(8), Int(9)])]
        ]
    );
    assert_eq!(
        db.execute("CREATE TABLE backup AS SELECT id,label FROM events WHERE id>1")?,
        2
    );
    assert_eq!(
        db.execute("INSERT INTO backup SELECT id+10,label FROM backup")?,
        2
    );
    assert_eq!(
        db.query("SELECT SUM(id) FROM backup")?.rows,
        [vec![Int(30)]]
    );
    db.execute("CREATE OR REPLACE TABLE backup AS SELECT COUNT(*) AS n FROM backup")?;
    assert_eq!(db.query("SELECT n FROM backup")?.rows, [vec![Int(4)]]);
    assert_eq!(db.execute("TRUNCATE TABLE events")?, 3);
    assert!(db.query("SELECT * FROM events")?.rows.is_empty());
    db.execute("DROP TABLE events")?;
    db.execute("DROP TABLE IF EXISTS events")?;
    assert!(db.query("SELECT * FROM events").is_err());
    assert_eq!(db.tables().len(), 1);
    Ok(())
}

#[test]
fn statement_atomicity_and_catalog_transactions() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE pairs(a INT64,b INT64)")?;
    let bound = Parameter::named("n", Type::Int64, Int(3));
    db.execute_with(
        "INSERT pairs VALUES (1,2),(@n,4)",
        std::slice::from_ref(&bound),
    )?;
    let before = db.tables().to_vec();
    assert!(
        db.execute("UPDATE pairs SET b=DIV(b,a-3) WHERE TRUE")
            .is_err()
    );
    assert!(
        db.execute("INSERT pairs VALUES(8,9),(10,DIV(1,0))")
            .is_err()
    );
    assert_eq!(db.tables(), before);
    let failed = db.transaction(|tx| {
        tx.execute("DELETE pairs WHERE a=1")?;
        tx.execute("CREATE TABLE temp_copy AS SELECT * FROM pairs")?;
        tx.execute("INSERT pairs VALUES ('bad',2)")
    });
    assert!(failed.is_err());
    assert_eq!(db.tables(), before);
    assert!(db.query("SELECT * FROM temp_copy").is_err());
    let changed = db.transaction(|tx| {
        tx.execute_with("UPDATE pairs SET a=b,b=a WHERE a=@n", &[bound])?;
        tx.execute("DELETE pairs WHERE a=1")
    })?;
    assert_eq!(changed, 1);
    assert_eq!(
        db.query("SELECT * FROM pairs")?.rows,
        [vec![Int(4), Int(3)]]
    );
    assert!(db.execute("SELECT 1").is_err());
    assert!(db.query("DELETE pairs WHERE TRUE").is_err());
    assert_eq!(db.tables()[0].rows.len(), 1);
    Ok(())
}

#[test]
fn merge_snapshot_and_first_clause() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE stock(id INT64, qty INT64)")?;
    db.execute("INSERT stock VALUES (1,8),(2,4),(3,6),(NULL,5)")?;
    db.execute("CREATE TABLE incoming(id INT64, qty INT64)")?;
    db.execute("INSERT incoming VALUES (1,-1),(2,7),(4,2),(NULL,3)")?;
    let merge = "MERGE stock t USING incoming s ON t.id=s.id
        WHEN MATCHED AND s.qty<0 THEN DELETE
        WHEN MATCHED THEN UPDATE SET qty=t.qty+s.qty
        WHEN NOT MATCHED BY SOURCE THEN UPDATE SET qty=0
        WHEN NOT MATCHED BY TARGET THEN INSERT (qty,id) VALUES (s.qty,s.id)";
    assert_eq!(db.execute(merge)?, 6);
    assert_eq!(
        db.query("SELECT id,qty FROM stock ORDER BY id,qty")?.rows,
        [
            vec![Null, Int(0)],
            vec![Null, Int(3)],
            vec![Int(2), Int(11)],
            vec![Int(3), Int(0)],
            vec![Int(4), Int(2)]
        ]
    );
    let before = db.tables().to_vec();
    let result = db.transaction(|tx| {
        tx.execute("INSERT incoming VALUES (2,77)")?;
        tx.execute(merge)
    });
    assert!(result.unwrap_err().contains("multiple source rows"));
    assert_eq!(db.tables(), before);
    assert_eq!(
        db.execute("MERGE stock t USING stock s ON FALSE WHEN NOT MATCHED THEN INSERT ROW")?,
        5
    );
    assert_eq!(db.tables()[0].rows.len(), 10);
    assert_eq!(db.execute("MERGE stock t USING (SELECT 2 AS k) s ON t.id>=s.k WHEN MATCHED AND t.qty=0 THEN DELETE")?,2);
    Ok(())
}

#[test]
fn alter_catalog_widening_and_rollback() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(id INT64, value STRING)")?;
    db.execute("INSERT t VALUES (7,'a'),(NULL,'b')")?;
    let q = db.prepare("SELECT * FROM t")?;
    db.execute("ALTER TABLE t ADD COLUMN note STRING")?;
    db.execute("ALTER TABLE t ADD COLUMN IF NOT EXISTS note STRING")?;
    assert!(q.execute(db.tables()).is_err());
    db.execute("ALTER TABLE t RENAME COLUMN value TO label")?;
    db.execute("ALTER TABLE t ALTER COLUMN id SET DATA TYPE DOUBLE")?;
    assert_eq!(
        db.query("SELECT id,label,note FROM t ORDER BY label")?.rows,
        [
            vec![number(7.0)?, Text("a".into()), Null],
            vec![Null, Text("b".into()), Null]
        ]
    );
    let before = db.tables().to_vec();
    assert!(
        db.transaction(|tx| {
            tx.execute("ALTER TABLE t DROP COLUMN note")?;
            tx.execute("ALTER TABLE t RENAME COLUMN label TO id")
        })
        .is_err()
    );
    assert_eq!(db.tables(), before);
    assert!(
        db.execute("ALTER TABLE t ALTER COLUMN id SET DATA TYPE STRING")
            .is_err()
    );
    db.execute("ALTER TABLE t DROP COLUMN note")?;
    db.execute("ALTER TABLE t DROP COLUMN IF EXISTS note")?;
    db.execute("ALTER TABLE t RENAME TO renamed")?;
    db.execute("ALTER TABLE IF EXISTS t ADD COLUMN x BOOL")?;
    assert_eq!(
        db.query("SELECT COUNT(*) FROM renamed")?.rows,
        [vec![Int(2)]]
    );
    assert!(db.query("SELECT * FROM t").is_err());
    Ok(())
}

#[test]
fn defaults_and_required_columns() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(id INT64 NOT NULL, qty INT64 DEFAULT 3+4 NOT NULL, label STRING DEFAULT 'new')")?;
    db.execute("CREATE TABLE IF NOT EXISTS t(id STRING)")?;
    db.execute("INSERT t(id) VALUES (1)")?;
    db.execute("INSERT t VALUES (2,DEFAULT,NULL)")?;
    db.execute("MERGE t USING (SELECT 3 AS k) s ON t.id=s.k WHEN NOT MATCHED THEN INSERT (id) VALUES (s.k)")?;
    assert_eq!(
        db.query("SELECT * FROM t ORDER BY id")?.rows,
        [
            vec![Int(1), Int(7), Text("new".into())],
            vec![Int(2), Int(7), Null],
            vec![Int(3), Int(7), Text("new".into())]
        ]
    );
    let before = db.tables().to_vec();
    for statement in [
        "INSERT t(qty) VALUES (5)",
        "INSERT t(id) VALUES (4),(NULL)",
        "UPDATE t SET qty=NULL WHERE id=2",
        "ALTER TABLE t ADD COLUMN x STRING NOT NULL",
        "ALTER TABLE t ALTER COLUMN qty SET DEFAULT 'wrong'",
        "CREATE TABLE p(id INT64 UNIQUE)",
        "CREATE TABLE c(id INT64 CHECK (id>0))",
    ] {
        assert!(db.execute(statement).is_err(), "{statement}");
        assert_eq!(db.tables(), before);
    }
    assert!(
        db.transaction(|tx| {
            tx.execute("ALTER TABLE t ALTER COLUMN qty SET DEFAULT 88")?;
            tx.execute("ALTER TABLE t ALTER COLUMN id DROP NOT NULL")?;
            tx.execute("UPDATE t SET qty=NULL WHERE TRUE")
        })
        .is_err()
    );
    assert!(db.execute("INSERT t(qty) VALUES (3)").is_err());
    db.execute("INSERT t(id) VALUES (4)")?;
    assert_eq!(
        db.query("SELECT qty FROM t WHERE id=4")?.rows,
        [vec![Int(7)]]
    );
    Ok(())
}

#[test]
fn alter_default_and_backfill() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(a STRING,id INT64)")?;
    db.execute("INSERT t(id) VALUES (1),(2)")?;
    db.execute("ALTER TABLE t ADD COLUMN b INT64 DEFAULT 9 NOT NULL")?;
    db.execute("ALTER TABLE t DROP COLUMN a")?;
    db.execute("ALTER TABLE t RENAME COLUMN b TO qty")?;
    db.execute("ALTER TABLE t ALTER COLUMN qty SET DEFAULT 11")?;
    db.execute("UPDATE t SET qty=DEFAULT WHERE id=2")?;
    db.execute("ALTER TABLE t ALTER COLUMN qty SET DATA TYPE DOUBLE")?;
    db.execute("INSERT t(id) VALUES (3)")?;
    db.execute("ALTER TABLE t ALTER COLUMN qty DROP DEFAULT")?;
    assert!(db.execute("INSERT t(id) VALUES (4)").is_err());
    db.execute("ALTER TABLE t ALTER COLUMN qty DROP NOT NULL")?;
    db.execute("INSERT t(id) VALUES (4)")?;
    assert_eq!(
        db.query("SELECT qty FROM t ORDER BY id")?.rows,
        [
            vec![number(9.0)?],
            vec![number(11.0)?],
            vec![number(11.0)?],
            vec![Null]
        ]
    );
    Ok(())
}

#[test]
fn returning_before_after_and_atomic_failure() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(id INT64,qty INT64 DEFAULT 9)")?;
    let (n, result) = db.execute_returning_with(
        "INSERT t(id) VALUES (1),(2) THEN RETURN WITH ACTION AS op id,qty",
        &[],
    )?;
    assert_eq!(n, 2);
    let result = result.unwrap();
    assert_eq!(result.columns, ["id", "qty", "op"]);
    assert_eq!(
        result.rows,
        [
            vec![Int(1), Int(9), Text("INSERT".into())],
            vec![Int(2), Int(9), Text("INSERT".into())]
        ]
    );
    let before = db.tables().to_vec();
    assert!(
        db.execute("UPDATE t SET qty=qty+2 WHERE TRUE THEN RETURN 1/(id-2) AS ratio")
            .is_err()
    );
    assert_eq!(db.tables(), before);
    let (n, result) = db.execute_returning_with(
        "DELETE t WHERE id=1 THEN RETURN WITH ACTION AS op qty+1 AS next",
        &[],
    )?;
    assert_eq!(n, 1);
    assert_eq!(result.unwrap().rows, [vec![Int(10), Text("DELETE".into())]]);
    let (n, result) = db.execute_returning_with("DELETE t WHERE id=1 THEN RETURN *", &[])?;
    assert_eq!(n, 0);
    assert_eq!(
        result.unwrap(),
        ResultSet {
            columns: vec!["id".into(), "qty".into()],
            rows: vec![]
        }
    );
    Ok(())
}

#[test]
fn update_from_snapshot_and_duplicates() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE t(id INT64,qty INT64)")?;
    db.execute("INSERT t VALUES (1,2),(2,5),(3,6),(NULL,7)")?;
    assert!(
        db.execute("UPDATE t a SET qty=b.qty FROM t b WHERE a.id=b.id+1 THEN RETURN id")
            .is_err()
    );
    let (n,result)=db.execute_returning_with(
        "UPDATE t a SET qty=b.qty FROM t b WHERE a.id=b.id+1 THEN RETURN WITH ACTION AS op a.id,a.qty,a.qty+1 AS next",&[])?;
    assert_eq!(n, 2);
    assert_eq!(
        result.unwrap().rows,
        [
            vec![Int(2), Int(2), Int(3), Text("UPDATE".into())],
            vec![Int(3), Int(5), Int(6), Text("UPDATE".into())]
        ]
    );
    assert_eq!(
        db.execute("UPDATE t a SET qty=b.qty+1 FROM t b WHERE b.id=a.id")?,
        3
    );
    assert_eq!(
        db.query("SELECT qty FROM t ORDER BY id")?.rows,
        [vec![Int(7)], vec![Int(3)], vec![Int(3)], vec![Int(6)]]
    );
    let before = db.tables().to_vec();
    let err = db
        .execute("UPDATE t a SET qty=b.id FROM t b WHERE a.qty=b.qty")
        .unwrap_err();
    assert!(err.contains("multiple source rows"), "{err}");
    assert_eq!(db.tables(), before);
    Ok(())
}

#[test]
fn joined_update_returns_source_and_target() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE tgt(x INT64);INSERT tgt VALUES(1),(2);CREATE TABLE src(y INT64);INSERT src VALUES(3)")?;
    let (n, r) = db.execute_returning_with(
        "UPDATE tgt t SET x=x+y FROM src s WHERE x=2 THEN RETURN t.x AS new_x,s.y AS inc",
        &[],
    )?;
    assert_eq!(n, 1);
    assert_eq!(r.unwrap().rows, [vec![Int(5), Int(3)]]);
    let (n,r)=db.execute_returning_with("DELETE FROM tgt AS t USING (SELECT 2 AS k UNION ALL SELECT 4 AS k) AS s WHERE t.x<s.k THEN RETURN t.x",&[])?;
    assert_eq!(n, 1);
    assert_eq!(r.unwrap().rows, [vec![Int(1)]]);
    Ok(())
}
