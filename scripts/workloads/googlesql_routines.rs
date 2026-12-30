//! Register signatures in the guest catalog. Query plans own immutable
//! Rust expression trees and never retain references into the guest.
use super::*;

impl Analyzer {
    pub(in super::super::super) fn with_routines(
        tables: &[Table],
        rules: &[TableRules],
        routines: &Routines,
    ) -> ResultOf<Self> {
        let mut a = Self::new(tables, rules)?;
        a.session = routines.session.clone();
        a.install_files(&routines.files)?;
        a.register_definitions(tables, &routines.definitions)?;
        Ok(a)
    }

    fn register_definitions(
        &mut self,
        tables: &[Table],
        definitions: &[(String, Rc<str>, DefinitionKind)],
    ) -> ResultOf<()> {
        let a = self;
        for (name, sql, kind) in definitions {
            let owner = a.analyze("w_0_2", sql, &[])?;
            // Keep the guest signature alive until the catalog is destroyed.
            a.routine_owners.push(owner.clone());
            let stmt = a.read("w_615_9", &owner)?;
            if *kind == DefinitionKind::Graph {
                a.register_graph(name, sql, tables)?;
                continue;
            }
            if *kind == DefinitionKind::View {
                if tables.iter().any(|t| t.name.eq_ignore_ascii_case(name)) {
                    return Err(format!("table {name} already exists"));
                }
                a.register_view(name, &stmt)?;
                continue;
            }
            if *kind == DefinitionKind::TableFunction {
                a.register_table_function(name, &stmt, sql)?;
                continue;
            }
            if a.num("w_1293_23", &stmt)? != 77
                || !matches!(a.num("w_993_8", &stmt)?, 1 | 4)
                || a.num("w_961_32", &stmt)? != 0
                || string(&a.read("w_961_34", &stmt)?)? != "SQL"
            {
                return Err("expected a SQL function".into());
            }
            a.reject_clauses(&stmt, &["w_961_39"])?;
            let aggregate = a.num("w_961_30", &stmt)? != 0;
            let body = a.read("w_961_26", &stmt)?;
            a.arguments = a
                .list("w_961_15", &stmt)?
                .iter()
                .map(|h| string(h))
                .collect::<ResultOf<_>>()?;
            let signature = a.read("w_961_64", &stmt)?;
            if body.is_empty() {
                a.register_template(name, &stmt, &signature, aggregate)?;
                continue;
            }
            let expression = a.expr(&body)?;
            if aggregate {
                let inner = a.aggregates("w_961_11", &stmt, 0)?;
                let mut constants = vec![];
                for (i, arg) in a.list("w_708_38", &signature)?.iter().enumerate() {
                    let options = a.read("w_701_48", arg)?;
                    if a.num("w_702_16", &options)? != 0 {
                        constants.push(i)
                    }
                }
                let depth = 1 + inner
                    .iter()
                    .filter_map(|(_, agg)| agg.user.as_ref().map(|u| u.depth))
                    .max()
                    .unwrap_or(0);
                if depth > 16 {
                    return Err("aggregate dependency depth exceeds 16".into());
                }
                a.user_aggregates.insert(
                    name.to_ascii_lowercase(),
                    Rc::new(UserAggregate {
                        inner,
                        expression,
                        constants,
                        depth,
                    }),
                );
            } else {
                a.routines
                    .insert(name.to_ascii_lowercase(), Rc::new(expression));
            }
            a.arguments.clear();
            a.ctes.clear();
            let mut req = encode(10, name.as_bytes());
            req.extend(encode(18, b"igata"));
            req.extend([24, if aggregate { 3 } else { 2 }]);
            req.extend(encode(34, take_field(10, &signature)?.0));
            let function = register(&mut a.vm, "w_700_1", &req)?;
            let mut req = encode(10, &a.catalog);
            req.extend(encode(18, &function));
            if a.num("w_1482_12", &req)? != 1 {
                return Err(format!("function {name} already exists"));
            }
        }
        Ok(())
    }
}

impl Database {
    pub(super) fn change_routine(
        &mut self,
        name: String,
        mode: u64,
        sql: &str,
        kind: DefinitionKind,
    ) -> ResultOf<()> {
        let existing = self
            .routines
            .definitions
            .iter()
            .position(|(n, _, k)| *k == kind && n.eq_ignore_ascii_case(&name));
        // A fresh declaration cannot affect earlier plans. Register it in the
        // current guest unless script constants could leak into its body.
        if existing.is_none()
            && matches!(mode, 1..=3)
            && self.analyzer.variables.is_empty()
            && self.analyzer.handler_message.is_none()
        {
            let definition = (name, Rc::from(sql), kind);
            if let Err(err) = self
                .analyzer
                .register_definitions(&self.tables, std::slice::from_ref(&definition))
            {
                // Failed registration can leave borrowed guest objects behind.
                self.analyzer = Analyzer::with_routines(&self.tables, &self.rules, &self.routines)?;
                return Err(err);
            }
            self.routines.definitions.push(definition);
            return Ok(());
        }
        let mut catalog = self.routines.clone();
        let definitions = &mut catalog.definitions;
        match (mode, existing) {
            (1, Some(_)) => {
                return Err(format!(
                    "{} {name} already exists",
                    if kind == DefinitionKind::View {
                        "view"
                    } else {
                        "function"
                    }
                ));
            }
            (3, Some(_)) | (5, None) => return Ok(()),
            (2, Some(i)) => definitions[i] = (name, Rc::from(sql), kind),
            (1..=3, None) => {
                definitions.push((name, Rc::from(sql), kind));
            }
            (4 | 5, Some(i)) => {
                definitions.remove(i);
            }
            (4, None) => {
                return Err(format!(
                    "unknown {} {name}",
                    if kind == DefinitionKind::View {
                        "view"
                    } else {
                        "function"
                    }
                ));
            }
            _ => return Err("unsupported function mode".into()),
        }
        // Rebuild in declaration order. A broken replacement or a DROP of a
        // function still needed by another definition leaves the old catalog.
        self.analyzer = Analyzer::with_routines(&self.tables, &self.rules, &catalog)?;
        self.routines = catalog;
        Ok(())
    }
}

#[test]
fn routine_lifetime_and_replacement() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TEMP FUNCTION plus_one(x INT64) AS (x+1)")?;
    db.execute("CREATE FUNCTION twice(x INT64) RETURNS INT64 AS (plus_one(plus_one(x)))")?;
    let old = db.prepare("SELECT twice(4), twice(CAST(NULL AS INT64))")?;
    assert_eq!(old.execute(&[])?.rows, [vec![Int(6), Null]]);
    db.execute("CREATE OR REPLACE TEMP FUNCTION plus_one(x INT64) AS (x+2)")?;
    assert_eq!(old.execute(&[])?.rows, [vec![Int(6), Null]]);
    assert_eq!(db.query("SELECT twice(4)")?.rows, [vec![Int(8)]]);
    assert!(db.execute("DROP FUNCTION plus_one").is_err());
    db.execute("CREATE TABLE t(x INT64)")?;
    db.execute("INSERT t VALUES (twice(1))")?;
    assert_eq!(db.query("SELECT plus_one(x) FROM t")?.rows, [vec![Int(7)]]);
    db.execute("DROP FUNCTION twice")?;
    db.execute("DROP FUNCTION plus_one")?;
    db.execute("DROP FUNCTION IF EXISTS plus_one")?;
    assert!(db.query("SELECT plus_one(1)").is_err());
    Ok(())
}
#[test]
fn routine_script_and_transactions() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("DECLARE k DEFAULT 3; CREATE TEMP FUNCTION compute(x INT64, y INT64) AS (x*y); BEGIN TRANSACTION; CREATE OR REPLACE TEMP FUNCTION compute(x INT64,y INT64) AS (x+y);ROLLBACK; SELECT compute(5,k);")?;
    assert_eq!(r.rows, [vec![Int(15)]]);
    let failure: ResultOf<()> = db.transaction(|tx| {
        tx.execute("DROP FUNCTION compute")?;
        Err("rollback".into())
    });
    assert!(failure.is_err());
    assert_eq!(
        db.evaluate(
            "compute(5,@a)",
            &[Parameter::named("a", Type::Int64, Int(4))]
        )?,
        Int(20)
    );
    assert!(
        db.execute("CREATE TEMP FUNCTION broken(x INT64) AS (x+unknown_name)")
            .is_err()
    );
    assert_eq!(db.evaluate("compute(2,3)", &[])?, Int(6));
    Ok(())
}

impl Analyzer {
    fn register_table_function(&mut self, name: &str, stmt: &[u8], sql: &str) -> ResultOf<()> {
        if self.num("w_1293_23", stmt)? != 89
            || !matches!(self.num("w_993_8", stmt)?, 1 | 4)
            || string(&self.read("w_999_24", stmt)?)? != "SQL"
        {
            return Err("expected SQL table function".into());
        }
        self.reject_clauses(stmt, &["w_999_29", "w_999_17"])?;
        self.arguments = self
            .list("w_999_11", stmt)?
            .iter()
            .map(|h| string(h))
            .collect::<ResultOf<_>>()?;
        let query = self.read("w_999_37", stmt)?;
        if query.is_empty() {
            return self.register_table_template(name, sql);
        }
        let input = self.scan(&query)?;
        self.arguments.clear();
        self.ctes.clear();
        let columns = self
            .list("w_999_33", stmt)?
            .iter()
            .map(|h| self.column("w_1307_6", h))
            .collect::<ResultOf<_>>()?;
        // The SQL TVF borrows its resolved declaration, owned by routine_owners.
        let function = register(&mut self.vm, "w_1476_0", &encode(10, stmt))?;
        let mut request = encode(10, &self.catalog);
        request.extend(encode(18, &function));
        if self.num("w_1482_84", &request)? != 1 {
            return Err("table function already registered".into());
        }
        self.table_functions.insert(
            name.to_ascii_lowercase(),
            Rc::new(TableFunction { input, columns }),
        );
        Ok(())
    }
    pub(in super::super) fn tvf_call(&mut self, node: &[u8]) -> ResultOf<Op> {
        let f = self.read("w_1417_35", node)?;
        let name = string(&self.read("w_1551_15", &f)?)?.to_ascii_lowercase();
        if self.native_clusters && cluster::matches(&name) {
            return self.cluster_input(node);
        }
        let body = self
            .table_functions
            .get(&name)
            .cloned()
            .ok_or("unregistered table function")?;
        let indices = column_offsets(&self.read("w_1417_16", node)?)?;
        let columns = indices
            .into_iter()
            .map(|i| body.columns.get(i).copied().ok_or("invalid TVF projection"))
            .collect::<Result<Vec<_>, _>>()?;
        let mut args = vec![];
        for arg in self.list("w_1417_12", node)? {
            let expr = self.read("w_1099_22", &arg)?;
            args.push(if !expr.is_empty() {
                Argument::Scalar(self.expr(&expr)?)
            } else {
                let scan = self.read("w_1099_54", &arg)?;
                if scan.is_empty() {
                    return Err("unsupported table function argument".into());
                }
                Argument::Table(Box::new(self.scan(&scan)?), self.ids("w_1099_13", &arg)?)
            });
        }
        Ok(Op::Call(body, args, columns))
    }
}
#[test]
fn table_function_lifetime_and_snapshot() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TEMP TABLE FUNCTION series(n INT64) AS (SELECT x AS id,x*x AS square FROM UNNEST(GENERATE_ARRAY(1,n)) x)")?;
    let old = db.prepare("SELECT square FROM series(3) WHERE id>1 ORDER BY id")?;
    db.execute(
        "CREATE OR REPLACE TEMP TABLE FUNCTION series(n INT64) AS (SELECT n AS id,1 AS square)",
    )?;
    assert_eq!(
        db.query("SELECT * FROM series(5)")?.rows,
        [vec![Int(5), Int(1)]]
    );
    db.execute("DROP TABLE FUNCTION series")?;
    assert_eq!(old.execute(&[])?.rows, [vec![Int(4)], vec![Int(9)]]);
    assert!(db.query("SELECT * FROM series(2)").is_err());
    Ok(())
}
#[test]
fn table_function_relations_and_arguments() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TABLE FUNCTION bump(src TABLE<id INT64>, step INT64) AS (SELECT id+step AS id FROM src); CREATE TABLE items(id INT64);INSERT items VALUES(1),(2); SELECT * FROM bump(TABLE items,3) ORDER BY id;")?;
    assert_eq!(r.rows, [vec![Int(4)], vec![Int(5)]]);
    assert_eq!(
        db.query("SELECT id FROM bump((SELECT * FROM bump((SELECT 7 AS id),3)),4)")?
            .rows,
        [vec![Int(14)]]
    );
    assert!(
        db.query("SELECT * FROM bump((SELECT 'abc' AS id),1)")
            .is_err()
    );
    Ok(())
}

#[test]
fn aggregate_routine_grouping_and_parameters() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TEMP AGGREGATE FUNCTION span(x INT64) AS (MAX(x)-MIN(x))")?;
    db.execute(
        "CREATE AGGREGATE FUNCTION scale(x INT64,k INT64 NOT AGGREGATE) AS (COALESCE(SUM(x),0)*k)",
    )?;
    let r = db.query(
        "SELECT MOD(x,2) AS k,span(x),scale(x,3) FROM UNNEST([1,2,3,3,4]) x GROUP BY k ORDER BY k",
    )?;
    assert_eq!(
        r.rows,
        [vec![Int(0), Int(2), Int(18)], vec![Int(1), Int(2), Int(21)]]
    );
    assert_eq!(
        db.query("SELECT span(x),scale(x,2) FROM UNNEST(ARRAY<INT64>[]) x")?
            .rows,
        [vec![Null, Int(0)]]
    );
    Ok(())
}
#[test]
fn aggregate_routine_dependencies_and_nulls() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TEMP AGGREGATE FUNCTION null_count(x INT64) AS(COUNTIF(x IS NULL)); CREATE TEMP AGGREGATE FUNCTION double_null_count(x INT64) AS(null_count(x)*2);SELECT double_null_count(x) FROM UNNEST([1,NULL,NULL,4]) x;")?;
    assert_eq!(r.rows, [vec![Int(4)]]);
    assert!(db.execute("DROP FUNCTION null_count").is_err());
    Ok(())
}

impl Analyzer {
    fn register_view(&mut self, name: &str, stmt: &[u8]) -> ResultOf<()> {
        if self.num("w_1293_23", stmt)? != 42 || !matches!(self.num("w_993_8", stmt)?, 1 | 4) {
            return Err("expected a view".into());
        }
        self.reject_clauses(stmt, &["w_1005_19"])?;
        let input = *self.input("w_1005_27", stmt)?;
        self.ctes.clear();
        let index = self.tables.len();
        let req = argument(encode(10, name.as_bytes()), (index + 1) as u64);
        let table = register(&mut self.vm, "w_1520_0", &req)?;
        self.tables.push(table.clone());
        if self.num("w_1005_17", stmt)? != 0 {
            register(&mut self.vm, "w_1520_29", &argument(encode(10, &table), 1))?;
        }
        let mut columns = vec![];
        for output in self.list("w_1005_23", stmt)? {
            let field = string(&self.read("w_1307_8", &output)?)?;
            let column = self.read("w_1307_6", &output)?;
            let ty = self.read("w_915_13", &column)?;
            columns.push(self.num("w_915_8", &column)?);
            let mut req = encode(10, name.as_bytes());
            req.extend(encode(18, field.as_bytes()));
            req.extend(encode(26, take_field(10, &ty)?.0));
            req.extend([40, 0]);
            let col = register(&mut self.vm, "w_1485_0", &req)?;
            let mut req = encode(10, &table);
            req.extend(encode(18, &col));
            register(&mut self.vm, "w_1520_4", &req)?;
        }
        let mut req = encode(10, &self.catalog);
        req.extend(encode(18, &table));
        register(&mut self.vm, "w_1482_79", &req)?;
        self.views
            .insert(index, Rc::new(TableFunction { input, columns }));
        Ok(())
    }
}

#[test]
fn view_tracks_rows_and_dependencies() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TABLE t(x INT64); CREATE VIEW v AS SELECT x+1 AS n FROM t; INSERT t VALUES(2),(4); CREATE TEMP VIEW delta AS SELECT MAX(n)-MIN(n) AS width FROM v; SELECT width FROM delta;")?;
    assert_eq!(r.rows, [vec![Int(2)]]);
    db.execute("UPDATE t SET x=x+3 WHERE x=4")?;
    assert_eq!(db.query("SELECT width FROM delta")?.rows, [vec![Int(5)]]);
    assert!(db.execute("DROP TABLE t").is_err());
    assert!(db.execute("DROP VIEW v").is_err());
    assert!(db.execute("DELETE v WHERE TRUE").is_err());
    db.execute("DROP VIEW delta")?;
    db.execute("DROP VIEW v")?;
    assert!(db.query("SELECT * FROM v").is_err());
    Ok(())
}
#[test]
fn view_rollback_and_replacement() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE VIEW v AS SELECT 1 AS x")?;
    let q = db.prepare("SELECT x FROM v")?;
    db.execute("CREATE OR REPLACE VIEW v AS SELECT 9 AS x")?;
    assert_eq!(q.execute(&[])?.rows, [vec![Int(1)]]);
    let r = db.script("BEGIN TRANSACTION; DROP VIEW v; ROLLBACK; SELECT x FROM v;")?;
    assert_eq!(r.rows, [vec![Int(9)]]);
    assert!(db.execute("CREATE TABLE v(i INT64)").is_err());
    Ok(())
}

#[test]
fn catalog_appends_across_single_byte_boundary() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    for n in 0..130 {
        db.execute(&format!("CREATE TEMP FUNCTION f{n}(x INT64) AS (x+{n})"))?;
    }
    db.execute("CREATE VIEW tail AS SELECT f129(f127(1)) AS v")?;
    assert_eq!(db.query("SELECT v FROM tail")?.rows, [vec![Int(257)]]);
    assert!(db.execute("DROP FUNCTION f129").is_err());
    assert_eq!(db.query("SELECT v FROM tail")?.rows, [vec![Int(257)]]);
    db.execute("CREATE TABLE items (id INT64)")?;
    assert_eq!(db.query("SELECT f128(v) FROM tail")?.rows, [vec![Int(385)]]);
    Ok(())
}

#[test]
fn safe_function_evaluates_arguments_outside_handler() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TEMP FUNCTION quotient(x INT64) AS (DIV(12, x))")?;
    assert_eq!(
        db.query("SELECT SAFE.quotient(3), SAFE.quotient(0)")?.rows,
        [vec![Int(4), Null]]
    );
    assert!(db.query("SELECT quotient(0)").is_err());
    assert!(db.query("SELECT SAFE.quotient(DIV(1, 0))").is_err());
    Ok(())
}

#[test]
fn view_recursive_columns() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE RECURSIVE VIEW counter AS SELECT 1 AS n UNION ALL SELECT n+1 FROM counter WHERE n<5")?;
    assert_eq!(
        db.query("SELECT n FROM counter ORDER BY n")?.rows,
        (1..=5).map(|n| vec![Int(n)]).collect::<Vec<_>>()
    );
    Ok(())
}
#[test]
fn view_named_columns() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE VIEW named (a,b) AS SELECT 1,2")?;
    assert_eq!(
        db.query("SELECT b,a FROM named")?.rows,
        [vec![Int(2), Int(1)]]
    );
    Ok(())
}
#[test]
fn view_partition_tables() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TABLE events(day DATE, user_id INT64) PARTITION BY day CLUSTER BY user_id;INSERT INTO events VALUES (DATE '2000-01-01',1); SELECT count(*) FROM events;")?;
    assert_eq!(r.rows, [vec![Int(1)]]);
    Ok(())
}

#[test]
fn view_layout_rewrites_and_rollback() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TABLE logs PARTITION BY day CLUSTER BY x AS SELECT DATE '2001-01-02' day,x FROM UNNEST([3,1,2]) x")?;
    assert_eq!(db.tables()[0].rows[0][1], Int(1));
    db.execute("INSERT logs VALUES (DATE '2001-01-01',8),(DATE '2001-01-01',4)")?;
    assert_eq!(db.tables()[0].rows[0][1], Int(4));
    db.execute("UPDATE logs SET x=9 WHERE x=4")?;
    assert_eq!(db.tables()[0].rows[0][1], Int(8));
    assert!(db.execute("ALTER TABLE logs DROP COLUMN day").is_err());
    assert_eq!(db.query("SELECT COUNT(*) FROM logs")?.rows, [vec![Int(5)]]);
    Ok(())
}
