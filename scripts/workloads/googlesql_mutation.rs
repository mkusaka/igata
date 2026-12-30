//! Mutations use the guest's resolved targets, expressions and column IDs.
//! Collect each change without touching the live table until evaluation succeeds.
use super::*;

enum Change {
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
        let a = &mut self.analyzer;
        let owner = a.analyze("w_0_2", sql, parameters)?;
        let result = a.read("w_615_9", &owner).and_then(|stmt| {
            let mut bindings = Row::default();
            for (i, p) in parameters.iter().enumerate() {
                bindings.insert(slot(i), p.value.clone());
            }
            a.change(&stmt, &Execution::new(&self.tables), &bindings)
        });
        a.ctes.clear();
        a.read("w_615_12", &owner)?;
        match result? {
            Change::Catalog(tables, count) => {
                *self = Self::new(tables)?;
                Ok(count)
            }
            Change::Data(i, table, count) => {
                validate(std::slice::from_ref(&table))?;
                self.tables[i] = table;
                Ok(count)
            }
        }
    }

    /// Run a transaction on a private snapshot. Only an Ok return commits.
    pub fn transaction<T>(&mut self, f: impl FnOnce(&mut Self) -> ResultOf<T>) -> ResultOf<T> {
        let mut staged = Self::new(self.tables.clone())?;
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
    fn declared_type(&mut self, ty: &[u8]) -> ResultOf<Type> {
        let kind = self.num("w_1559_96", ty)?;
        let array = kind == 17;
        let scalar = if array {
            let a = self.read("w_1559_1", ty)?;
            let element = self.read("w_651_14", &a)?;
            self.num("w_1559_96", &element)?
        } else {
            kind
        };
        let ty = match scalar {
            3 => &Type::Int64,
            6 => &Type::Bool,
            8 => &Type::Double,
            9 => &Type::String,
            11 => &Type::Date,
            _ => return Err("unsupported table column type".into()),
        };
        Ok(if array { Type::Array(ty) } else { *ty })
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
        db: &Execution<'_>,
        outer: &Row,
    ) -> ResultOf<Change> {
        if self.num("w_993_8", s)? != 1 || self.num("w_1002_30", s)? != 0 {
            return Err("unsupported table scope or value table".into());
        }
        self.reject_clauses(
            s,
            &[
                "w_1002_13",
                "w_1002_17",
                "w_1002_23",
                "w_1002_24",
                "w_1002_26",
                "w_1002_32",
                "w_1002_35",
                "w_1002_39",
            ],
        )?;
        if ctas {
            self.reject_clauses(s, &["w_996_11", "w_996_19"])?
        } else {
            self.reject_clauses(s, &["w_1001_10", "w_1001_12", "w_1001_16", "w_1001_20"])?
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
        for c in self.list("w_1002_19", s)? {
            self.reject_clauses(&c, &["w_920_9", "w_920_13", "w_920_15", "w_920_17"])?;
            let field = string(&self.read("w_920_19", &c)?)?;
            let ty = self.read("w_920_33", &c)?;
            columns.push((field, self.declared_type(&ty)?));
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
            vec![]
        };
        let count = rows.len();
        let mut tables = db.tables.to_vec();
        let t = Table {
            name,
            columns,
            rows,
        };
        if let Some(i) = existing {
            tables[i] = t
        } else {
            tables.push(t)
        }
        Ok(Change::Catalog(tables, count))
    }
    fn insert_rows(
        &mut self,
        s: &[u8],
        table: &Table,
        db: &Execution<'_>,
        outer: &Row,
    ) -> ResultOf<Vec<Vec<Value>>> {
        if self.num("w_1241_36", s)? != 1 {
            return Err("unsupported INSERT mode".into());
        }
        self.reject_clauses(
            s,
            &[
                "w_1241_18",
                "w_1241_32",
                "w_1241_49",
                "w_1241_77",
                "w_1241_102",
            ],
        )?;
        let mut targets = vec![];
        for c in self.list("w_1241_28", s)? {
            targets.push(index(table, &string(&self.read("w_915_9", &c)?)?)?);
        }
        let query = self.read("w_1241_51", s)?;
        let values = if query.is_empty() {
            let mut rows = vec![];
            for item in self.list("w_1241_79", s)? {
                db.rows(1)?;
                let mut row = vec![];
                for val in self.list("w_1237_13", &item)? {
                    let expr = self.read("w_1015_12", &val)?;
                    row.push(self.expr(&expr)?.eval(outer, db)?);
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
            .map(|values| {
                if values.len() != targets.len() {
                    return Err("INSERT width mismatch".into());
                }
                db.bytes(table.columns.len() * std::mem::size_of::<Value>())?;
                let mut row = vec![Null; table.columns.len()];
                for (&col, value) in targets.iter().zip(values) {
                    row[col] = value
                }
                Ok(row)
            })
            .collect()
    }
    fn change(&mut self, s: &[u8], db: &Execution<'_>, outer: &Row) -> ResultOf<Change> {
        let kind = self.num("w_1293_23", s)?;
        let getter = match kind {
            91 | 41 => return self.create_table(s, kind == 41, db, outer),
            51 => {
                let ty = string(&self.read("w_1051_17", s)?)?;
                if !ty.eq_ignore_ascii_case("table") || self.num("w_1051_6", s)? != 1 {
                    return Err("expected DROP TABLE".into());
                }
                let name = self.single_name("w_1051_11", s)?;
                let mut tables = db.tables.to_vec();
                tables.retain(|t| !t.name.eq_ignore_ascii_case(&name));
                if tables.len() == db.tables.len() && self.num("w_1051_8", s)? == 0 {
                    return Err(format!("unknown table {name}"));
                }
                return Ok(Change::Catalog(tables, 0));
            }
            64 => "w_1241_100",
            65 => {
                self.reject_clauses(s, &["w_1023_11", "w_1023_28", "w_1023_42"])?;
                "w_1023_38"
            }
            67 => {
                self.reject_clauses(s, &["w_1447_14", "w_1447_20", "w_1447_42", "w_1447_58"])?;
                "w_1447_56"
            }
            134 => {
                self.reject_clauses(s, &["w_1425_16"])?;
                "w_1425_14"
            }
            _ => return Err("expected supported DDL or DML statement".into()),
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
        if kind == 134 {
            return Ok(Change::Data(i, table, original.rows.len()));
        }
        if kind == 64 {
            let rows = self.insert_rows(s, original, db, outer)?;
            let n = rows.len();
            if original.rows.len().saturating_add(n) > 1_000_000 {
                return Err("table row limit exceeded".into());
            }
            table.rows = original.rows.clone();
            table.rows.extend(rows);
            return Ok(Change::Data(i, table, n));
        }
        let where_node = self.read(if kind == 67 { "w_1447_70" } else { "w_1023_44" }, s)?;
        let predicate = self.expr(&where_node)?;
        let mut updates = vec![];
        if kind == 67 {
            for item in self.list("w_1447_66", s)? {
                let target = self.read("w_1441_40", &item)?;
                if self.num("w_1293_23", &target)? != 7 {
                    return Err("expected simple update target".into());
                }
                let col = self.read("w_925_6", &target)?;
                let name = string(&self.read("w_915_9", &col)?)?;
                let val = self.read("w_1441_38", &item)?;
                let expr = self.read("w_1015_12", &val)?;
                updates.push((index(original, &name)?, self.expr(&expr)?));
            }
        }
        db.rows(original.rows.len())?;
        let mut count = 0;
        for input in &original.rows {
            let mut row = outer.clone();
            for (&id, &col) in scan.ids.iter().zip(cols) {
                row.insert(id, input[col].clone())
            }
            if predicate.eval(&row, db)? == Bool(true) {
                count += 1;
                if kind == 65 {
                    continue;
                }
                let mut output = input.clone();
                for (col, expr) in &updates {
                    output[*col] = expr.eval(&row, db)?
                }
                table.rows.push(output);
            } else {
                table.rows.push(input.clone())
            }
        }
        Ok(Change::Data(i, table, count))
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
