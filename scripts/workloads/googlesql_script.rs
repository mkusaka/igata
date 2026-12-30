//! Decode guest ParseScript into owned statement spans before any DDL
//! replaces the analyzer. Re-analyze each executed statement in its catalog.
use super::*;

enum Statement<'s> {
    Query(&'s str),
    Write(&'s str),
    Begin(bool),
    Commit,
    Rollback,
    Declare(Vec<String>, Option<&'s str>, Option<&'s str>),
    Assign(String, &'s str),
    Assert(&'s str, String),
    Block(Vec<Self>),
    If(Vec<(&'s str, Vec<Self>)>, Vec<Self>),
    While(Option<&'s str>, Vec<Self>),
    Break,
    Continue,
    Return,
}

impl Analyzer {
    fn script<'s>(&mut self, sql: &'s str) -> ResultOf<Vec<Statement<'s>>> {
        if sql.len() > 1 << 20 {
            return Err("SQL text exceeds 1 MiB".into());
        }
        let options = register(&mut self.vm, "w_765_0", &[])?;
        let owner = (|| {
            // SetLanguageOptions moves the source object. Configure the
            // parser's own options without draining the analyzer features.
            let lang = self.read("w_765_11", &encode(10, &options))?;
            configure_language(&mut self.vm, lang)?;
            let mut request = encode(10, sql.as_bytes());
            request.extend(encode(18, &options));
            let reply = register(&mut self.vm, "w_0_10", &request)?;
            Ok::<_, String>(encode(10, take_field(18, &reply)?.0))
        })();
        let parsed = owner.and_then(|owner| {
            let result = (|| {
                let script = self.read("w_766_5", &owner)?;
                let list = self.read("w_492_0", &script)?;
                self.statements(sql, &list, 0)
            })();
            self.read("w_766_9", &owner)?;
            result
        });
        self.read("w_765_16", &encode(10, &options))?;
        parsed
    }
    fn ast_children(&mut self, node: &[u8]) -> ResultOf<Vec<Handle>> {
        if node.is_empty() {
            return Ok(vec![]);
        }
        let n = self.num("w_380_32", node)?;
        if n > 4096 {
            return Err("script node list exceeds 4096".into());
        }
        (0..n)
            .map(|i| self.read("w_380_26", &argument(node.to_vec(), i)))
            .collect()
    }
    fn span<'s>(&mut self, sql: &'s str, node: &[u8]) -> ResultOf<&'s str> {
        let range = self.read("w_380_8", node)?;
        let start = self.read("w_759_13", &range)?;
        let end = self.read("w_759_8", &range)?;
        let a = usize::try_from(self.num("w_758_4", &start)?).map_err(|_| "bad start")?;
        let b = usize::try_from(self.num("w_758_4", &end)?).map_err(|_| "bad end")?;
        sql.get(a..b)
            .ok_or_else(|| "invalid guest statement span".into())
    }
    fn child_span<'s>(
        &mut self,
        sql: &'s str,
        node: &[u8],
        method: &str,
    ) -> ResultOf<Option<&'s str>> {
        let child = self.read(method, node)?;
        if child.is_empty() {
            Ok(None)
        } else {
            self.span(sql, &child).map(Some)
        }
    }
    fn statements<'s>(
        &mut self,
        sql: &'s str,
        list: &[u8],
        depth: u8,
    ) -> ResultOf<Vec<Statement<'s>>> {
        if depth >= 32 {
            return Err("script nesting exceeds 32".into());
        }
        use Statement::*;
        let mut out = vec![];
        for node in self.ast_children(list)? {
            let n = &node;
            let kind = string(&self.read("w_380_7", n)?)?;
            let statement = match kind.as_str() {
                "QueryStatement" => Query(self.span(sql, n)?),
                "BeginStatement" => {
                    let modes = self.read("w_75_0", n)?;
                    let modes = self.ast_children(&modes)?;
                    let read_only = match modes.as_slice() {
                        [] => false,
                        [m] if string(&self.read("w_380_7", m)?)? == "TransactionReadWriteMode" => {
                            match self.num("w_562_0", m)? {
                                2 => true,
                                3 => false,
                                _ => return Err("invalid transaction mode".into()),
                            }
                        }
                        _ => return Err("unsupported transaction mode".into()),
                    };
                    Begin(read_only)
                }
                "CommitStatement" => Commit,
                "RollbackStatement" => Rollback,
                "VariableDeclaration" => {
                    let ids = self.read("w_585_2", n)?;
                    let names = self
                        .ast_children(&ids)?
                        .iter()
                        .map(|item| Ok(string(&self.read("w_323_1", item)?)?.to_ascii_lowercase()))
                        .collect::<ResultOf<_>>()?;
                    Declare(
                        names,
                        self.child_span(sql, n, "w_585_1")?,
                        self.child_span(sql, n, "w_585_0")?,
                    )
                }
                "SingleAssignment" => {
                    let id = self.read("w_514_1", n)?;
                    Assign(
                        string(&self.read("w_323_1", &id)?)?.to_ascii_lowercase(),
                        self.child_span(sql, n, "w_514_0")?
                            .ok_or("missing assignment")?,
                    )
                }
                "AssertStatement" => {
                    let message = self.read("w_68_0", n)?;
                    let message = if message.is_empty() {
                        "assertion failed".into()
                    } else {
                        string(&self.read("w_529_2", &message)?)?
                    };
                    Assert(
                        self.child_span(sql, n, "w_68_1")?
                            .ok_or("missing assertion")?,
                        message,
                    )
                }
                "BeginEndBlock" => {
                    self.reject_clauses(n, &["w_74_2", "w_74_0"])?;
                    let body = self.read("w_74_3", n)?;
                    Block(self.statements(sql, &body, depth + 1)?)
                }
                "IfStatement" => {
                    let cond = self
                        .child_span(sql, n, "w_330_0")?
                        .ok_or("missing condition")?;
                    let body = self.read("w_330_3", n)?;
                    let mut branches = vec![(cond, self.statements(sql, &body, depth + 1)?)];
                    let other = self.read("w_330_2", n)?;
                    for next in self.ast_children(&other)? {
                        let cond = self
                            .child_span(sql, &next, "w_188_1")?
                            .ok_or("missing condition")?;
                        let body = self.read("w_188_0", &next)?;
                        branches.push((cond, self.statements(sql, &body, depth + 1)?));
                    }
                    let fallback = self.read("w_330_1", n)?;
                    If(branches, self.statements(sql, &fallback, depth + 1)?)
                }
                "WhileStatement" => {
                    self.reject_clauses(n, &["w_363_2"])?;
                    let body = self.read("w_363_1", n)?;
                    While(
                        self.child_span(sql, n, "w_589_0")?,
                        self.statements(sql, &body, depth + 1)?,
                    )
                }
                "BreakStatement" | "ContinueStatement" => {
                    self.reject_clauses(n, &["w_88_2"])?;
                    if kind == "BreakStatement" {
                        Break
                    } else {
                        Continue
                    }
                }
                "ReturnStatement" => Return,
                _ if self.num("w_380_19", n)? != 0 => Write(self.span(sql, n)?),
                _ => return Err(format!("unsupported script statement {kind}")),
            };
            out.push(statement);
        }
        Ok(out)
    }

    fn variable(&mut self, name: &str, ty: Type, value: Value) -> ResultOf<()> {
        // A typed catalog constant lets GoogleSQL resolve column shadowing.
        // The native expression decoder substitutes the current value.
        let ty = catalog_type(&mut self.vm, &self.factory, ty)?;
        let placeholder = register(&mut self.vm, "w_1570_22", &ty)?;
        let mut req = encode(10, name.as_bytes());
        req.extend(encode(18, &placeholder));
        let constant = register(&mut self.vm, "w_1489_0", &req)?;
        let mut req = encode(10, &self.catalog);
        req.extend(encode(18, &constant));
        self.read("w_1482_8", &req)?;
        self.variables.insert(name.to_owned(), value);
        Ok(())
    }
    fn script_type(&mut self, sql: &str, parameters: &[Parameter]) -> ResultOf<Type> {
        let owner = self.analyze("w_0_0", sql, parameters)?;
        let ty = (|| {
            let expr = self.read("w_615_7", &owner)?;
            let ty = self.read("w_1075_10", &expr)?;
            self.declared_type(&ty)
        })();
        self.read("w_615_12", &owner)?;
        ty
    }
}

#[derive(PartialEq)]
enum Flow {
    Next,
    Break,
    Continue,
    Return,
}

struct Script<'a> {
    db: &'a mut Database,
    parameters: &'a [Parameter],
    variables: Vec<(String, Type, Value)>,
    transaction: Option<(Vec<Table>, Rules, bool)>,
    last: Option<ResultSet>,
    remaining: usize,
}

impl Database {
    /// Execute a parsed script, returning the last query, THEN RETURN
    /// projection or affected_rows count. Unclosed transactions roll back.
    pub fn script(&mut self, sql: &str) -> ResultOf<ResultSet> {
        self.script_with(sql, &[])
    }
    pub fn script_with(&mut self, sql: &str, parameters: &[Parameter]) -> ResultOf<ResultSet> {
        if parameters.iter().any(|p| p.name.is_none()) {
            return Err("scripts require named parameters".into());
        }
        let statements = self.analyzer.script(sql)?;
        let mut state = Script {
            db: self,
            parameters,
            variables: vec![],
            transaction: None,
            last: None,
            remaining: 10_000,
        };
        let result = state.block(&statements);
        if let Some((tables, rules, _)) = state.transaction.take() {
            state.db.tables = tables;
            state.db.rules = rules;
            state.reload()?;
            result?;
            return Err("unclosed transaction rolled back".into());
        }
        if matches!(result?, Flow::Break | Flow::Continue) {
            return Err("loop control outside loop".into());
        }
        Ok(state.last.unwrap_or_else(|| affected(0)))
    }
}
fn affected(count: usize) -> ResultSet {
    ResultSet {
        columns: vec!["affected_rows".into()],
        rows: vec![vec![Int(count as i64)]],
    }
}
impl Script<'_> {
    fn step(&mut self) -> ResultOf<()> {
        self.remaining = self
            .remaining
            .checked_sub(1)
            .ok_or("script exceeds 10000 steps")?;
        Ok(())
    }
    fn condition(&mut self, sql: &str) -> ResultOf<bool> {
        match self.db.evaluate(sql, self.parameters)? {
            Bool(v) => Ok(v),
            Null => Ok(false),
            _ => Err("expected boolean condition".into()),
        }
    }
    fn reload(&mut self) -> ResultOf<()> {
        self.db.analyzer = Analyzer::new(&self.db.tables, &self.db.rules)?;
        self.install()
    }
    fn install(&mut self) -> ResultOf<()> {
        for (name, ty, value) in &self.variables {
            self.db.analyzer.variable(name, *ty, value.clone())?;
        }
        Ok(())
    }
    fn block(&mut self, block: &[Statement<'_>]) -> ResultOf<Flow> {
        let old = self.variables.len();
        let flow = self.run(block);
        if self.variables.len() != old {
            self.variables.truncate(old);
            self.reload()?;
        }
        flow
    }
    fn run(&mut self, block: &[Statement<'_>]) -> ResultOf<Flow> {
        use Statement::*;
        let mut declarations = true;
        for stmt in block {
            self.step()?;
            declarations &= matches!(stmt, Declare(..));
            match stmt {
                Begin(read_only) => {
                    if self.transaction.is_some() {
                        return Err("transaction already active".into());
                    }
                    self.transaction =
                        Some((self.db.tables.clone(), self.db.rules.clone(), *read_only));
                }
                Commit | Rollback => {
                    let (tables, rules, _) =
                        self.transaction.take().ok_or("no active transaction")?;
                    if matches!(stmt, Rollback) {
                        self.db.tables = tables;
                        self.db.rules = rules;
                        self.reload()?;
                    }
                }
                Query(sql) => self.last = Some(self.db.query_with(sql, self.parameters)?),
                Write(sql) => {
                    if matches!(self.transaction, Some((_, _, true))) {
                        return Err("write in read-only transaction".into());
                    }
                    let (count, rows) = self.db.execute_returning_with(sql, self.parameters)?;
                    self.last = Some(rows.unwrap_or_else(|| affected(count)));
                    if self.db.analyzer.variables.is_empty() && !self.variables.is_empty() {
                        self.install()?
                    }
                }
                Declare(names, ty, default) => {
                    if !declarations {
                        return Err("DECLARE must precede statements in its block".into());
                    }
                    let ty = if let Some(kind) = ty {
                        self.db
                            .analyzer
                            .script_type(&format!("CAST(NULL AS {kind})"), &[])?
                    } else {
                        self.db
                            .analyzer
                            .script_type(default.ok_or("missing variable type")?, self.parameters)?
                    };
                    let value = if let Some(expr) = default {
                        self.db.evaluate(expr, self.parameters)?
                    } else {
                        Null
                    };
                    if !ty.accepts(&value) {
                        return Err("DECLARE type mismatch".into());
                    }
                    for name in names {
                        if self.db.analyzer.variables.contains_key(name) {
                            return Err(format!("duplicate variable {name}"));
                        }
                        if self.variables.len() >= 127 {
                            return Err("too many variables".into());
                        }
                        self.variables.push((name.clone(), ty, value.clone()));
                        self.db.analyzer.variable(name, ty, value.clone())?;
                    }
                }
                Assign(name, expr) => {
                    let value = self.db.evaluate(expr, self.parameters)?;
                    let (_, ty, v) = self
                        .variables
                        .iter_mut()
                        .find(|(n, _, _)| n == name)
                        .ok_or("unknown script variable")?;
                    if !ty.accepts(&value) {
                        return Err("SET type mismatch".into());
                    }
                    *v = value.clone();
                    self.db.analyzer.variables.insert(name.clone(), value);
                }
                Assert(cond, message) => {
                    if !self.condition(cond)? {
                        return Err(message.clone());
                    }
                }
                Block(body) => {
                    let f = self.block(body)?;
                    if f != Flow::Next {
                        return Ok(f);
                    }
                }
                If(branches, fallback) => {
                    let mut chosen = fallback;
                    for (cond, body) in branches {
                        if self.condition(cond)? {
                            chosen = body;
                            break;
                        }
                    }
                    let f = self.block(chosen)?;
                    if f != Flow::Next {
                        return Ok(f);
                    }
                }
                While(cond, body) => loop {
                    self.step()?;
                    if let Some(test) = cond
                        && !self.condition(test)?
                    {
                        break;
                    }
                    match self.block(body)? {
                        Flow::Next | Flow::Continue => (),
                        Flow::Break => break,
                        Flow::Return => return Ok(Flow::Return),
                    }
                },
                Break => return Ok(Flow::Break),
                Continue => return Ok(Flow::Continue),
                Return => return Ok(Flow::Return),
            }
        }
        Ok(Flow::Next)
    }
}

#[test]
fn script_transaction_spans_and_cleanup() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let result=db.script_with("CREATE TABLE t(id INT64 PRIMARY KEY,s STRING);-- ;\n BEGIN TRANSACTION; INSERT t VALUES (1,'é;λ'); COMMIT; /* ; */ BEGIN TRANSACTION READ WRITE; INSERT t VALUES(2,@text);ROLLBACK; BEGIN TRANSACTION READ ONLY;SELECT * FROM t; COMMIT;",&[Parameter::named("text",Type::String,Text("ok".into()))])?;
    assert_eq!(result.rows, [vec![Int(1), Text("é;λ".into())]]);
    for sql in [
        "COMMIT;",
        "ROLLBACK;",
        "BEGIN TRANSACTION; DELETE t WHERE TRUE;",
        "BEGIN TRANSACTION;BEGIN TRANSACTION;",
        "BEGIN TRANSACTION READ ONLY;DELETE t WHERE TRUE; COMMIT;",
        "BEGIN TRANSACTION; DROP TABLE t; ASSERT FALSE AS 'stop';COMMIT;",
        "BEGIN TRANSACTION;INSERT t VALUES(2,'x');INSERT t VALUES(1,'y');COMMIT;",
        "INSERT t VALUES(2,'x'); SELECT FROM",
    ] {
        assert!(db.script(sql).is_err(), "{sql}");
        assert_eq!(db.query("SELECT * FROM t")?, result);
    }
    assert_eq!(
        db.script("BEGIN TRANSACTION; UPDATE t SET id=3 WHERE TRUE THEN RETURN id;COMMIT;")?
            .rows,
        [vec![Int(3)]]
    );
    Ok(())
}

#[test]
fn script_control_and_variable_resolution() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let result=db.script_with("DECLARE n INT64 DEFAULT @start; DECLARE total DEFAULT 0; CREATE TABLE counts(n INT64); WHILE n>0 DO SET n=n-1; IF n=3 THEN CONTINUE; ELSEIF n=0 THEN BREAK; ELSE INSERT counts VALUES(n); SET total=total+n; END IF; END WHILE; BEGIN DECLARE k INT64 DEFAULT 2; ASSERT k=2 AS 'nested'; END; SELECT n,total FROM counts ORDER BY n; RETURN; ASSERT FALSE;",&[Parameter::named("start",Type::Int64,Int(5))])?;
    assert_eq!(
        result.rows,
        [
            vec![Int(1), Int(7)],
            vec![Int(2), Int(7)],
            vec![Int(4), Int(7)]
        ]
    );
    assert!(db.query("SELECT total").is_err());
    assert_eq!(
        db.script("DECLARE x STRING; LOOP SET x='a;b'; BREAK; END LOOP; SELECT x;")?
            .rows,
        [vec![Text("a;b".into())]]
    );
    assert_eq!(db.script("ASSERT FALSE AS 'test';").unwrap_err(), "test");
    assert!(db.script("DECLARE k INT64; SET k='wrong';").is_err());
    assert!(db.query("SELECT k").is_err());
    assert!(db.script("LOOP END LOOP;").unwrap_err().contains("10000"));
    Ok(())
}
