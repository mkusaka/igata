//! Pipe scans preserve their source row identities. Forks materialize each
//! shared input exactly once, even for volatile expressions. Side results
//! stay within this execution and are never printed implicitly.
use super::*;
type Output = Vec<(String, Column)>;
pub(in super::super) enum Operator {
    Assert(Box<Scan>, Expr, Expr),
    Describe(Box<Scan>, String),
    Log(Box<Scan>, Box<Scan>, Output),
    Finish(Box<Scan>),
    Shared(usize),
    Sequence(Vec<(Scan, Option<Output>)>),
}
fn emit(db: &Execution<'_>, output: &Output, rows: &[Row]) -> ResultOf<()> {
    let mut results = Vec::with_capacity(rows.len());
    for row in rows {
        let mut values = Vec::with_capacity(output.len());
        for (_, id) in output {
            let value = lookup(row, *id)?;
            db.bytes(std::mem::size_of::<Value>())?;
            db.payload(&value)?;
            values.push(value)
        }
        results.push(values)
    }
    db.pipe_results.borrow_mut().push(ResultSet {
        columns: output.iter().map(|(name, _)| name.clone()).collect(),
        rows: results,
    });
    Ok(())
}
impl Operator {
    pub(in super::super) fn run(
        &self,
        db: &Execution<'_>,
        outer: &Row,
        recursive: Option<(&[Column], &[Row])>,
    ) -> ResultOf<Vec<Row>> {
        Ok(match self {
            Self::Assert(input, condition, message) => {
                let rows = input.rows_with(db, outer, recursive)?;
                for row in &rows {
                    if condition.eval(row, db)? != Bool(true) {
                        return Err(match message.eval(row, db)? {
                            Text(msg) if !msg.is_empty() => format!("pipe assertion failed: {msg}"),
                            _ => "pipe assertion failed".into(),
                        });
                    }
                }
                rows
            }
            Self::Describe(input, text) => {
                db.bytes(text.len())?;
                db.pipe_results.borrow_mut().push(ResultSet {
                    columns: vec!["schema".into()],
                    rows: vec![vec![Text(text.clone())]],
                });
                input.rows_with(db, outer, recursive)?
            }
            Self::Log(input, side, columns) => {
                let rows = input.rows_with(db, outer, recursive)?;
                let output = side.rows_with(db, outer, Some((&input.ids, &rows)))?;
                emit(db, columns, &output)?;
                rows
            }
            Self::Finish(input) => {
                input.rows_with(db, outer, recursive)?;
                vec![]
            }
            Self::Shared(index) => db
                .pipe_sources
                .borrow()
                .get(*index)
                .ok_or("missing shared pipeline")?
                .clone(),
            Self::Sequence(parts) => {
                let mut last = vec![];
                for (n, (part, output)) in parts.iter().enumerate() {
                    let rows = part.rows_with(db, outer, recursive)?;
                    if let Some(columns) = output {
                        if n + 1 == parts.len() {
                            last = rows
                        } else if !columns.is_empty() {
                            emit(db, columns, &rows)?
                        }
                    } else {
                        db.pipe_sources.borrow_mut().push(rows)
                    }
                }
                db.pipe_sources.borrow_mut().clear();
                last
            }
        })
    }
}
impl Analyzer {
    fn output_columns(
        &mut self,
        method: &str,
        node: &[u8],
        mut fields: Option<&mut Vec<(String, Type)>>,
    ) -> ResultOf<Output> {
        self.list(method, node)?
            .iter()
            .map(|col| {
                let name = string(&self.read("w_1307_8", col)?)?;
                let column = self.read("w_1307_6", col)?;
                if let Some(schema) = &mut fields {
                    let ty = self.read("w_915_13", &column)?;
                    schema.push((name.clone(), self.declared_type(&ty)?));
                }
                Ok((name, self.num("w_915_8", &column)?))
            })
            .collect()
    }
    pub(super) fn pipeline_scan(&mut self, node: &[u8], kind: u64) -> ResultOf<Op> {
        let pipe = match kind {
            252 => {
                let text = string(&self.read("w_1403_8", node)?)?;
                Operator::Describe(self.input("w_1403_10", node)?, text)
            }
            253 => {
                let condition = self.read("w_889_8", node)?;
                let msg = self.read("w_889_12", node)?;
                Operator::Assert(
                    self.input("w_889_10", node)?,
                    self.expr(&condition)?,
                    self.expr(&msg)?,
                )
            }
            273 => {
                let input = self.input("w_1251_8", node)?;
                let schema = self.read("w_1251_12", node)?;
                let cols = self.output_columns("w_1309_13", &schema, None)?;
                let sub = self.read("w_1251_20", node)?;
                Operator::Log(input, self.input("w_1407_11", &sub)?, cols)
            }
            _ => Operator::Finish(self.input("w_1091_8", node)?),
        };
        Ok(Op::Pipeline(Box::new(pipe)))
    }
    fn pipe_leaf(
        &mut self,
        stmt: &[u8],
        fields: Option<&mut Vec<(String, Type)>>,
    ) -> ResultOf<(Scan, Output)> {
        match self.num("w_1293_23", stmt)? {
            39 => {
                let cols = self.output_columns("w_1335_13", stmt, fields)?;
                Ok((*self.input("w_1335_17", stmt)?, cols))
            }
            317 => Ok((*self.input("w_1423_10", stmt)?, vec![])),
            _ => Err("expected query statement".into()),
        }
    }
    pub(super) fn pipeline_statement(
        &mut self,
        stmt: &[u8],
        mut fields: Option<&mut Vec<(String, Type)>>,
    ) -> ResultOf<(Scan, Output)> {
        if self.num("w_1293_23", stmt)? != 288 {
            return self.pipe_leaf(stmt, fields);
        }
        let list = self.list("w_1291_13", stmt)?;
        let mut parts = vec![];
        let mut shared = 0;
        let mut output = vec![];
        let mut ids = vec![];
        for (i, item) in list.iter().enumerate() {
            if self.num("w_1293_23", item)? == 289 {
                let entry = self.read("w_1009_12", item)?;
                let name = string(&self.read("w_1457_13", &entry)?)?;
                let source = self.input("w_1457_15", &entry)?;
                let op = Op::Pipeline(Box::new(Operator::Shared(shared)));
                self.ctes.insert(
                    name,
                    Rc::new(Scan {
                        ids: source.ids.clone(),
                        op,
                    }),
                );
                shared += 1;
                parts.push((*source, None))
            } else {
                let last = i + 1 == list.len();
                let (scan, cols) = self.pipe_leaf(item, if last { fields.take() } else { None })?;
                if last {
                    output = cols.clone();
                    ids = scan.ids.clone()
                }
                parts.push((scan, Some(cols)))
            }
        }
        let op = Op::Pipeline(Box::new(Operator::Sequence(parts)));
        Ok((Scan { ids, op }, output))
    }
}

#[test]
fn pipeline_branches_assertions_and_diagnostics() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE nums(x INT64); INSERT nums VALUES(1),(2);")?;
    assert_eq!(db.query("TABLE nums")?.rows, [vec![Int(1)], vec![Int(2)]]);
    let r = db.query(
        "FROM nums |> ASSERT x>0 |> IF TRUE THEN (|> SELECT x+1 AS y) ELSE (|> SELECT x-1 AS y)",
    )?;
    assert_eq!(r.rows, [vec![Int(2)], vec![Int(3)]]);
    assert!(
        db.query("FROM nums |> ASSERT x<2, 'too large'")
            .err()
            .is_some_and(|s| s.contains("too large"))
    );
    let outputs = db.query_results(
        "FROM nums |> LOG (|> SELECT x*3 AS log_value) |> SELECT x",
        &[],
    )?;
    assert_eq!(outputs.len(), 2);
    assert_eq!(outputs[0].rows, [vec![Int(3)], vec![Int(6)]]);
    assert_eq!(outputs[1].rows, [vec![Int(1)], vec![Int(2)]]);
    let outputs = db.query_results("FROM nums |> STATIC_DESCRIBE |> FINISH", &[])?;
    assert_eq!(outputs.len(), 1);
    assert!(matches!(&outputs[0].rows[0][0],Text(s) if s.contains("INT64")));
    Ok(())
}
#[test]
fn pipeline_fork_and_tee_reuse_rows() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE nums(x INT64); INSERT nums VALUES(1),(2);")?;
    let outputs = db.query_results(
        "FROM nums |> EXTEND RAND() AS r |> FORK (|> SELECT r), (|> SELECT r)",
        &[],
    )?;
    assert_eq!(outputs.len(), 2);
    assert_eq!(outputs[0].rows, outputs[1].rows);
    let outputs = db.query_results("FROM nums |> TEE (|> SELECT x+10 AS y)", &[])?;
    assert_eq!(outputs[0].rows, [vec![Int(11)], vec![Int(12)]]);
    assert_eq!(outputs[1].rows, [vec![Int(1)], vec![Int(2)]]);
    Ok(())
}

pub(super) fn may_rewrite(sql: &str) -> bool {
    if !sql.contains("|>") {
        return false;
    }
    let lower = sql.to_ascii_lowercase();
    ["insert", "create", "call"]
        .iter()
        .any(|key| lower.contains(key))
}

impl Analyzer {
    // Parse table arguments and write targets with the guest grammar.
    // The rewritten target reuses ordinary CTAS and INSERT validation.
    pub(super) fn expand_pipe_targets(&mut self, sql: &str) -> ResultOf<String> {
        let root = self.parse_script(sql, |a, list| a.graph_node(sql, list, 0))?;
        let Some(query) = root.find("QueryStatement").and_then(|s| s.find("Query")) else {
            return Ok(sql.into());
        };
        let mut from = query.span.as_ptr() as usize - sql.as_ptr() as usize;
        let mut text = String::new();
        for pipe in &query.children {
            if !matches!(
                pipe.kind.as_str(),
                "PipeInsert" | "PipeCreateTable" | "PipeCall"
            ) {
                continue;
            }
            let start = pipe.span.as_ptr() as usize - sql.as_ptr() as usize;
            text.push_str(sql.get(from..start).ok_or("invalid pipe span")?);
            from = start + pipe.span.len();
            let input = format!("SELECT * FROM ({text}\n)");
            text = match pipe.kind.as_str() {
                "PipeInsert" => format!("{} {input}", pipe.get("InsertStatement")?.span),
                "PipeCreateTable" => {
                    format!("{} AS {input}", pipe.get("CreateTableStatement")?.span)
                }
                _ => {
                    let tvf = pipe.get("TVF")?;
                    let path = tvf.get("PathExpression")?.span;
                    let mut args = vec![format!("({input})")];
                    args.extend(
                        tvf.children
                            .iter()
                            .filter(|arg| arg.kind == "TVFArgument")
                            .map(|arg| arg.span.into()),
                    );
                    let alias = tvf.find("Alias").map_or("", |n| n.span);
                    format!("SELECT * FROM {path}({}) {alias}", args.join(","))
                }
            };
            if text.len() > 1 << 20 {
                return Err("pipe expansion limit exceeded".into());
            }
        }
        if text.is_empty() {
            return Ok(sql.into());
        }
        text.push_str(sql.get(from..).ok_or("invalid pipe suffix")?);
        Ok(text)
    }
}
#[test]
fn pipeline_typed_calls_and_table_writes() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script(
        "CREATE TABLE src(x INT64); INSERT src VALUES (1),(2);
       CREATE TABLE FUNCTION bump(items ANY TABLE,n INT64) AS (SELECT x+n AS y FROM items);
       FROM src |> CALL bump(4) |> CREATE TABLE outbox;",
    )?;
    assert_eq!(
        db.query("SELECT y FROM outbox ORDER BY y")?.rows,
        [vec![Int(5)], vec![Int(6)]]
    );
    assert_eq!(
        db.execute("FROM src |> WHERE x=1 |> INSERT INTO outbox(y)")?,
        1
    );
    let r=db.script("BEGIN TRANSACTION; SELECT 7 AS k |> INSERT INTO outbox(y); ROLLBACK; SELECT y FROM outbox ORDER BY y")?;
    assert_eq!(r.rows, [vec![Int(1)], vec![Int(5)], vec![Int(6)]]);
    Ok(())
}
#[test]
fn pipeline_joined_delete() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script("CREATE TABLE src(x INT64);INSERT src VALUES(1),(2),(3);CREATE TABLE excluded(v INT64);INSERT excluded VALUES(1),(1),(3)")?;
    assert_eq!(
        db.execute("DELETE FROM src AS s USING excluded AS e WHERE s.x=e.v")?,
        2
    );
    assert_eq!(db.query("TABLE src")?.rows, [vec![Int(2)]]);
    Ok(())
}
