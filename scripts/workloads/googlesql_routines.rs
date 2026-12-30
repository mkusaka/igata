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
        for (name, sql) in &routines.functions {
            let owner = a.analyze("w_0_2", sql, &[])?;
            // Keep the guest signature alive until the catalog is destroyed.
            a.routine_owners.push(owner.clone());
            let stmt = a.read("w_615_9", &owner)?;
            if a.num("w_1293_23", &stmt)? != 77
                || !matches!(a.num("w_993_8", &stmt)?, 1 | 4)
                || a.num("w_961_30", &stmt)? != 0
                || a.num("w_961_32", &stmt)? != 0
                || string(&a.read("w_961_34", &stmt)?)? != "SQL"
            {
                return Err("expected a scalar SQL function".into());
            }
            a.reject_clauses(&stmt, &["w_961_11", "w_961_39"])?;
            let body = a.read("w_961_26", &stmt)?;
            a.arguments = a
                .list("w_961_15", &stmt)?
                .iter()
                .map(|h| string(h))
                .collect::<ResultOf<_>>()?;
            let expression = a.expr(&body)?;
            a.arguments.clear();
            a.ctes.clear();
            let signature = a.read("w_961_64", &stmt)?;
            let mut req = encode(10, name.as_bytes());
            req.extend(encode(18, b"igata"));
            req.extend([24, 2]); // FunctionEnums_ModeScalar
            req.extend(encode(34, take_field(10, &signature)?.0));
            let function = register(&mut a.vm, "w_700_1", &req)?;
            let mut req = encode(10, &a.catalog);
            req.extend(encode(18, &function));
            if a.num("w_1482_12", &req)? != 1 {
                return Err(format!("function {name} already exists"));
            }
            a.routines
                .insert(name.to_ascii_lowercase(), Rc::new(expression));
        }
        Ok(a)
    }
}

impl Database {
    pub(super) fn change_routine(&mut self, name: String, mode: u64, sql: &str) -> ResultOf<()> {
        let mut catalog = self.routines.clone();
        let definitions = &mut catalog.functions;
        let existing = definitions
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(&name));
        match (mode, existing) {
            (1, Some(_)) => return Err(format!("function {name} already exists")),
            (3, Some(_)) | (5, None) => return Ok(()),
            (2, Some(i)) => definitions[i] = (name, Rc::from(sql)),
            (1..=3, None) => {
                if definitions.len() >= 127 {
                    return Err("too many SQL functions".into());
                }
                definitions.push((name, Rc::from(sql)));
            }
            (4 | 5, Some(i)) => {
                definitions.remove(i);
            }
            (4, None) => return Err(format!("unknown function {name}")),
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
