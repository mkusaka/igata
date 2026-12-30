//! Decode guest ParseScript into owned statement spans before any DDL
//! replaces the analyzer. Re-analyze each executed statement in its catalog.
use super::*;

#[path = "googlesql_procedures.rs"]
mod procedures;
use procedures::{Actual, Definition};
enum Statement<'s> {
    Define(Definition<'s>),
    Call(String, Vec<Actual<'s>>),
    Query(&'s str),
    Write(&'s str),
    Begin(bool),
    Commit,
    Rollback,
    Declare(Vec<String>, Option<&'s str>, Option<&'s str>),
    Assign(String, &'s str),
    Assert(&'s str, String),
    Block(Option<String>, Vec<Self>, Option<Vec<Self>>),
    Raise(Option<&'s str>),
    Multi(Vec<String>, &'s str),
    Dynamic(&'s str, Vec<String>, Vec<(&'s str, Option<String>)>),
    Repeat(Option<String>, Vec<Self>, &'s str),
    For(Option<String>, String, &'s str, Vec<Self>),
    If(Option<&'s str>, Vec<(&'s str, Vec<Self>)>, Vec<Self>),
    While(Option<String>, Option<&'s str>, Vec<Self>),
    Break(Option<String>),
    Continue(Option<String>),
    Return,
}

fn check_labels<'a>(
    stmts: &'a [Statement<'_>],
    scope: &mut Vec<(&'a Option<String>, bool)>,
) -> ResultOf<()> {
    use Statement::*;
    for stmt in stmts {
        match stmt {
            While(label, _, body)
            | Repeat(label, body, _)
            | For(label, _, _, body)
            | Block(label, body, _) => {
                if label.is_some() && scope.iter().any(|(active, _)| *active == label) {
                    return Err("duplicate active label".into());
                }
                scope.push((label, !matches!(stmt, Block(..))));
                check_labels(body, scope)?;
                if let Block(_, _, Some(handler)) = stmt {
                    check_labels(handler, scope)?
                }
                scope.pop();
            }
            If(_, branches, otherwise) => {
                for (_, body) in branches {
                    check_labels(body, scope)?
                }
                check_labels(otherwise, scope)?;
            }
            Break(label) | Continue(label)
                if !scope.iter().rev().any(|(active, is_loop)| {
                    if label.is_none() {
                        *is_loop
                    } else {
                        *active == label && (*is_loop || matches!(stmt, Break(_)))
                    }
                }) =>
            {
                return Err("unknown or invalid control flow target".into());
            }
            _ => (),
        }
    }
    Ok(())
}

impl Analyzer {
    fn label(&mut self, method: &str, n: &[u8]) -> ResultOf<Option<String>> {
        let label = self.read(method, n)?;
        if label.is_empty() {
            return Ok(None);
        }
        let id = self.read("w_354_0", &label)?;
        Ok(Some(
            string(&self.read("w_323_1", &id)?)?.to_ascii_lowercase(),
        ))
    }

    fn script<'s>(&mut self, sql: &'s str) -> ResultOf<Vec<Statement<'s>>> {
        self.parse_script(sql, |a, list| a.statements(sql, list, 0))
    }

    pub(in super::super) fn parse_script<T>(
        &mut self,
        sql: &str,
        visit: impl FnOnce(&mut Self, &[u8]) -> ResultOf<T>,
    ) -> ResultOf<T> {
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
                visit(self, &list)
            })();
            self.read("w_766_9", &owner)?;
            result
        });
        self.read("w_765_16", &encode(10, &options))?;
        parsed
    }
    pub(in super::super) fn ast_children(&mut self, node: &[u8]) -> ResultOf<Vec<Handle>> {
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
    pub(in super::super) fn span<'s>(&mut self, sql: &'s str, node: &[u8]) -> ResultOf<&'s str> {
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
    fn script_names(&mut self, ids: &[u8]) -> ResultOf<Vec<String>> {
        self.ast_children(ids)?
            .iter()
            .map(|item| Ok(string(&self.read("w_323_1", item)?)?.to_ascii_lowercase()))
            .collect()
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
                "CreateProcedureStatement" => Define(self.procedure_definition(sql, n)?),
                "DropStatement" if self.num("w_181_5", n)? == 11 => Define(self.procedure_drop(n)?),
                "CallStatement" => self.procedure_call(sql, n)?,
                "QueryStatement" => {
                    let text = self.span(sql, n)?;
                    if (text.to_ascii_lowercase().contains("graph") || pipeline::may_rewrite(text))
                        && self.graph_node(sql, n, 0)?.has_write()
                    {
                        Write(text)
                    } else {
                        Query(text)
                    }
                }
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
                    let names = self.script_names(&ids)?;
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
                "AssignmentFromStruct" => {
                    let ids = self.read("w_69_1", n)?;
                    Multi(
                        self.script_names(&ids)?,
                        self.child_span(sql, n, "w_69_0")?
                            .ok_or("missing assigned struct")?,
                    )
                }
                "ExecuteImmediateStatement" => {
                    let into = self.read("w_194_0", n)?;
                    let names = if into.is_empty() {
                        vec![]
                    } else {
                        let ids = self.read("w_195_0", &into)?;
                        self.script_names(&ids)?
                    };
                    let args = self.read("w_194_2", n)?;
                    let mut params = vec![];
                    for arg in self.ast_children(&args)? {
                        let alias = self.read("w_196_0", &arg)?;
                        let name = if alias.is_empty() {
                            None
                        } else {
                            Some(string(&self.read("w_20_1", &alias)?)?)
                        };
                        params.push((
                            self.child_span(sql, &arg, "w_196_1")?
                                .ok_or("missing USING value")?,
                            name,
                        ));
                    }
                    Dynamic(
                        self.child_span(sql, n, "w_194_1")?
                            .ok_or("missing dynamic SQL")?,
                        names,
                        params,
                    )
                }
                "RaiseStatement" => Raise(self.child_span(sql, n, "w_460_1")?),
                "ForInStatement" => {
                    let label = self.label("w_363_2", n)?;
                    let id = self.read("w_212_1", n)?;
                    let name = string(&self.read("w_323_1", &id)?)?.to_ascii_lowercase();
                    let query = self
                        .child_span(sql, n, "w_212_0")?
                        .ok_or("missing loop query")?;
                    let body = self.read("w_363_1", n)?;
                    For(label, name, query, self.statements(sql, &body, depth + 1)?)
                }
                "RepeatStatement" => {
                    let label = self.label("w_363_2", n)?;
                    let body = self.read("w_363_1", n)?;
                    let until = self.read("w_470_0", n)?;
                    Repeat(
                        label,
                        self.statements(sql, &body, depth + 1)?,
                        self.child_span(sql, &until, "w_578_0")?
                            .ok_or("missing UNTIL condition")?,
                    )
                }
                "CaseStatement" => {
                    let selector = self.child_span(sql, n, "w_94_1")?;
                    let clauses = self.read("w_94_2", n)?;
                    let mut branches = vec![];
                    for branch in self.ast_children(&clauses)? {
                        let test = self
                            .child_span(sql, &branch, "w_586_2")?
                            .ok_or("missing WHEN")?;
                        let body = self.read("w_586_0", &branch)?;
                        branches.push((test, self.statements(sql, &body, depth + 1)?));
                    }
                    let other = self.read("w_94_0", n)?;
                    If(selector, branches, self.statements(sql, &other, depth + 1)?)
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
                    let label = self.label("w_74_2", n)?;
                    let handlers = self.read("w_74_0", n)?;
                    let handler = match self.ast_children(&handlers)?.as_slice() {
                        [] => None,
                        [only] => {
                            let body = self.read("w_192_0", only)?;
                            Some(self.statements(sql, &body, depth + 1)?)
                        }
                        _ => return Err("unexpected exception handler list".into()),
                    };
                    let body = self.read("w_74_3", n)?;
                    Block(label, self.statements(sql, &body, depth + 1)?, handler)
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
                    If(None, branches, self.statements(sql, &fallback, depth + 1)?)
                }
                "WhileStatement" => {
                    let label = self.label("w_363_2", n)?;
                    let body = self.read("w_363_1", n)?;
                    While(
                        label,
                        self.child_span(sql, n, "w_589_0")?,
                        self.statements(sql, &body, depth + 1)?,
                    )
                }
                "BreakStatement" | "ContinueStatement" => {
                    let label = self.label("w_88_2", n)?;
                    if kind == "BreakStatement" {
                        Break(label)
                    } else {
                        Continue(label)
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

    fn variable(&mut self, name: &str, ty: &VariableType, value: Value) -> ResultOf<()> {
        // A typed catalog constant lets GoogleSQL resolve column shadowing.
        // The native expression decoder substitutes the current value.
        let ty = match ty {
            VariableType::Regular(ty) => {
                catalog_type(&mut self.vm, &self.factory, &self.messages, *ty)?
            }
            VariableType::Loop(fields) => {
                let mut request = encode(10, &self.factory);
                for (name, ty) in fields {
                    let ty = catalog_type(&mut self.vm, &self.factory, &self.messages, *ty)?;
                    let mut field = encode(10, name.as_bytes());
                    field.extend(encode(18, take_field(10, &ty)?.0));
                    request.extend(encode(18, &field));
                }
                let response = register(&mut self.vm, "w_1561_35", &request)?;
                encode(10, take_field(18, &response)?.0)
            }
        };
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
    Break(Option<String>),
    Continue(Option<String>),
    Return,
}

enum VariableType {
    Regular(Type),
    Loop(Vec<(String, Type)>),
}

struct Script<'a> {
    db: &'a mut Database,
    parameters: &'a [Parameter],
    variables: Vec<(String, VariableType, Value)>,
    bindings: Execution<'static>,
    transaction: Option<(Vec<Table>, Rules, Routines, bool)>,
    last: Option<ResultSet>,
    call_depth: u8,
    remaining: usize,
    message: Option<String>,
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
        check_labels(&statements, &mut vec![])?;
        let mut state = Script {
            db: self,
            parameters,
            variables: vec![],
            bindings: Execution::new(&[]),
            transaction: None,
            last: None,
            call_depth: 0,
            remaining: 10_000,
            message: None,
        };
        let result = state.block(&statements);
        if let Some((tables, rules, routines, _)) = state.transaction.take() {
            state.db.tables = tables;
            state.db.rules = rules;
            state.db.routines = routines;
            state.reload()?;
            result?;
            return Err("unclosed transaction rolled back".into());
        }
        if matches!(result?, Flow::Break(_) | Flow::Continue(_)) {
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
        self.db.analyzer =
            Analyzer::with_routines(&self.db.tables, &self.db.rules, &self.db.routines)?;
        self.install()
    }
    fn install(&mut self) -> ResultOf<()> {
        if let Some(message) = &self.message {
            let a = &mut self.db.analyzer;
            let ty = catalog_type(&mut a.vm, &a.factory, &a.messages, Type::String)?;
            let mut req = encode(10, &a.options);
            req.extend(encode(18, b"error"));
            req.extend(encode(18, b"message"));
            req.extend(encode(26, take_field(10, &ty)?.0));
            a.read("w_611_5", &req)?;
            a.handler_message = Some(message.clone());
        }
        for (name, ty, value) in &self.variables {
            self.db.analyzer.variable(name, ty, value.clone())?;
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
    fn assign(&mut self, names: &[String], values: Vec<Value>) -> ResultOf<()> {
        if names.len() != values.len() {
            return Err("assignment width mismatch".into());
        }
        let mut seen = BTreeSet::new();
        let mut updates = vec![];
        for (name, value) in names.iter().zip(values) {
            if !seen.insert(name) {
                return Err("duplicate assignment target".into());
            }
            let i = self
                .variables
                .iter()
                .position(|(n, _, _)| n == name)
                .ok_or("unknown script variable")?;
            let VariableType::Regular(ty) = self.variables[i].1 else {
                return Err("read-only loop variable".into());
            };
            if !ty.accepts(&value) {
                return Err("SET type mismatch".into());
            }
            self.bindings.payload(&value)?;
            updates.push((i, value));
        }
        for (i, value) in updates {
            self.variables[i].2 = value.clone();
            self.db
                .analyzer
                .variables
                .insert(self.variables[i].0.clone(), value);
        }
        Ok(())
    }
    fn dynamic(
        &mut self,
        expr: &str,
        names: &[String],
        args: &[(&str, Option<String>)],
    ) -> ResultOf<()> {
        let Text(sql) = self.db.evaluate(expr, self.parameters)? else {
            return Err("EXECUTE IMMEDIATE expects SQL text".into());
        };
        let mut params = vec![];
        for (sql, name) in args {
            let ty = self.db.analyzer.script_type(sql, self.parameters)?;
            let value = self.db.evaluate(sql, self.parameters)?;
            params.push(Parameter {
                name: name.clone(),
                ty,
                value,
            });
        }
        let statements = self.db.analyzer.script(&sql)?;
        // Dynamic text belongs to a fresh variable namespace. Only USING
        // arguments cross the boundary, always via parameter slots.
        let result = match statements.as_slice() {
            [Statement::Query(query)] => {
                let mut analyzer =
                    Analyzer::with_routines(&self.db.tables, &self.db.rules, &self.db.routines)?;
                analyzer
                    .prepare(query, &self.db.tables, &params)?
                    .run(&self.db.tables, None)?
            }
            [Statement::Write(write)] if names.is_empty() => {
                if matches!(self.transaction, Some((_, _, _, true))) {
                    return Err("write in read-only transaction".into());
                }
                self.db.analyzer =
                    Analyzer::with_routines(&self.db.tables, &self.db.rules, &self.db.routines)?;
                let result = self.db.execute_returning_with(write, &params);
                self.install()?;
                let (n, r) = result?;
                r.unwrap_or_else(|| affected(n))
            }
            _ => return Err("EXECUTE IMMEDIATE requires one SQL statement".into()),
        };
        if names.is_empty() {
            self.last = Some(result);
            return Ok(());
        }
        if result.columns.len() != names.len() || result.rows.len() > 1 {
            return Err("invalid EXECUTE INTO result shape".into());
        }
        self.assign(
            names,
            result
                .rows
                .into_iter()
                .next()
                .unwrap_or_else(|| vec![Null; names.len()]),
        )
    }
    fn iterate(
        &mut self,
        label: &Option<String>,
        name: &str,
        query: &str,
        body: &[Statement<'_>],
    ) -> ResultOf<Flow> {
        if self.db.analyzer.variables.contains_key(name) {
            return Err("invalid FOR variable".into());
        }
        let mut schema = vec![];
        let plan = self.db.analyzer.prepare_query(
            query,
            &self.db.tables,
            self.parameters,
            Some(&mut schema),
        )?;
        let result = plan.run(&self.db.tables, None)?;
        if result.rows.is_empty() {
            return Ok(Flow::Next);
        }
        let mark = self.variables.len();
        self.variables
            .push((name.to_owned(), VariableType::Loop(schema), Null));
        let flow = (|| {
            self.db
                .analyzer
                .variable(name, &self.variables[mark].1, Null)?;
            for values in result.rows {
                self.step()?;
                let value = Struct(result.columns.iter().cloned().zip(values).collect());
                self.bindings.payload(&value)?;
                self.variables[mark].2 = value.clone();
                self.db.analyzer.variables.insert(name.to_owned(), value);
                match self.block(body)? {
                    Flow::Break(to) if to.is_none() || &to == label => break,
                    Flow::Continue(to) if to.is_none() || &to == label => continue,
                    Flow::Next => (),
                    other => return Ok(other),
                }
            }
            Ok(Flow::Next)
        })();
        self.variables.truncate(mark);
        self.reload()?;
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
                    self.transaction = Some((
                        self.db.tables.clone(),
                        self.db.rules.clone(),
                        self.db.routines.clone(),
                        *read_only,
                    ));
                }
                Commit | Rollback => {
                    let (tables, rules, routines, _) =
                        self.transaction.take().ok_or("no active transaction")?;
                    if matches!(stmt, Rollback) {
                        self.db.tables = tables;
                        self.db.rules = rules;
                        self.db.routines = routines;
                        self.reload()?;
                    }
                }
                Define(def) => self.define_procedure(def)?,
                Call(name, args) => self.call_procedure(name, args)?,
                Query(sql) => self.last = Some(self.db.query_with(sql, self.parameters)?),
                Write(sql) => {
                    if matches!(self.transaction, Some((_, _, _, true))) {
                        return Err("write in read-only transaction".into());
                    }
                    let (count, rows) = self.db.execute_returning_with(sql, self.parameters)?;
                    self.last = Some(rows.unwrap_or_else(|| affected(count)));
                    if self.db.analyzer.variables.len() != self.variables.len()
                        || self.db.analyzer.handler_message != self.message
                    {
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
                    // Charge repeated defaults and check the whole statement
                    // before cloning any values into the live scope.
                    let mut declared = BTreeSet::new();
                    for name in names {
                        if !declared.insert(name) || self.db.analyzer.variables.contains_key(name) {
                            return Err(format!("duplicate variable {name}"));
                        }
                        self.bindings
                            .bytes(name.len() + std::mem::size_of::<Value>())?;
                        self.bindings.payload(&value)?;
                    }
                    for name in names {
                        self.variables.push((
                            name.clone(),
                            VariableType::Regular(ty),
                            value.clone(),
                        ));
                        self.db.analyzer.variable(
                            name,
                            &VariableType::Regular(ty),
                            value.clone(),
                        )?;
                    }
                }
                Assign(name, expr) => {
                    let value = self.db.evaluate(expr, self.parameters)?;
                    self.assign(std::slice::from_ref(name), vec![value])?;
                }
                Multi(names, expr) => {
                    let values = match self.db.evaluate(expr, self.parameters)? {
                        Struct(fields) => fields.into_iter().map(|(_, v)| v).collect(),
                        Null => vec![Null; names.len()],
                        _ => return Err("expected struct assignment".into()),
                    };
                    self.assign(names, values)?;
                }
                Dynamic(sql, names, args) => self.dynamic(sql, names, args)?,
                Raise(expr) => {
                    if let Some(expr) = expr {
                        let Text(message) = self.db.evaluate(expr, self.parameters)? else {
                            return Err("expected error message".into());
                        };
                        return Err(message);
                    }
                    return Err(self
                        .message
                        .clone()
                        .ok_or("RAISE outside exception handler")?);
                }
                For(label, name, query, body) => {
                    let result = self.iterate(label, name, query, body)?;
                    if result != Flow::Next {
                        return Ok(result);
                    }
                }
                Repeat(label, body, test) => loop {
                    self.step()?;
                    match self.block(body)? {
                        Flow::Break(to) if to.is_none() || &to == label => break,
                        Flow::Continue(to) if to.is_none() || &to == label => (),
                        Flow::Next => (),
                        other => return Ok(other),
                    }
                    if self.condition(test)? {
                        break;
                    }
                },
                Assert(cond, message) => {
                    if !self.condition(cond)? {
                        return Err(message.clone());
                    }
                }
                Block(label, body, handler) => {
                    let f = match (self.block(body), handler) {
                        (Err(error), Some(handler)) if self.remaining > 0 => {
                            let previous = self.message.replace(error);
                            self.reload()?;
                            let result = self.block(handler);
                            self.message = previous;
                            self.reload()?;
                            result?
                        }
                        (result, _) => result?,
                    };
                    if matches!(&f,Flow::Break(Some(to)) if Some(to)==label.as_ref()) {
                        continue;
                    }
                    if f != Flow::Next {
                        return Ok(f);
                    }
                }
                If(selector, branches, fallback) => {
                    let selector = selector
                        .map(|e| self.db.evaluate(e, self.parameters))
                        .transpose()?;
                    let mut chosen = fallback;
                    for (cond, body) in branches {
                        let hit = if let Some(value) = &selector {
                            equal(value, &self.db.evaluate(cond, self.parameters)?) == Bool(true)
                        } else {
                            self.condition(cond)?
                        };
                        if hit {
                            chosen = body;
                            break;
                        }
                    }
                    let f = self.block(chosen)?;
                    if f != Flow::Next {
                        return Ok(f);
                    }
                }
                While(label, cond, body) => loop {
                    self.step()?;
                    if let Some(test) = cond
                        && !self.condition(test)?
                    {
                        break;
                    }
                    match self.block(body)? {
                        Flow::Next => (),
                        Flow::Continue(to) if to.is_none() || &to == label => continue,
                        Flow::Break(to) if to.is_none() || &to == label => break,
                        other => return Ok(other),
                    }
                },
                Break(label) => return Ok(Flow::Break(label.clone())),
                Continue(label) => return Ok(Flow::Continue(label.clone())),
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

#[test]
fn procedural_repeat_case_and_multi_assignment() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("DECLARE n,s INT64 DEFAULT 0; REPEAT SET (n,s)=(n+1,s+n); UNTIL n=4 END REPEAT; CASE s WHEN 6 THEN SET s=9; ELSE SET s=0; END CASE; CASE WHEN s=9 THEN SELECT s,n; ELSE RAISE USING MESSAGE='unexpected'; END CASE;")?;
    assert_eq!(r.rows, [vec![Int(9), Int(4)]]);
    Ok(())
}
#[test]
fn procedural_handler_and_rethrow() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let result=db.script("CREATE TABLE t(x INT64); BEGIN BEGIN TRANSACTION; INSERT t VALUES(2); RAISE USING MESSAGE='oops'; EXCEPTION WHEN ERROR THEN ROLLBACK; SELECT @@error.message AS msg, COUNT(*) AS n FROM t; END;")?;
    assert_eq!(result.rows, [vec![Text("oops".into()), Int(0)]]);
    assert!(db.query("SELECT @@error.message").is_err());
    assert_eq!(
        db.script("BEGIN ASSERT FALSE AS 'stop'; EXCEPTION WHEN ERROR THEN RAISE; END;")
            .unwrap_err(),
        "stop"
    );
    Ok(())
}
#[test]
fn procedural_dynamic_parameters_and_scope() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("DECLARE x,y INT64 DEFAULT 1; EXECUTE IMMEDIATE 'SELECT @v+2,5' INTO x,y USING x AS v; EXECUTE IMMEDIATE 'CREATE TEMP TABLE t(z INT64)'; EXECUTE IMMEDIATE 'INSERT t VALUES (?)' USING x+y; SELECT * FROM t;")?;
    assert_eq!(r.rows, [vec![Int(8)]]);
    assert!(
        db.script("DECLARE x DEFAULT 4; EXECUTE IMMEDIATE 'SELECT x';")
            .is_err()
    );
    assert!(
        db.script("EXECUTE IMMEDIATE 'DELETE t WHERE TRUE; SELECT 2';")
            .is_err()
    );
    assert_eq!(db.query("SELECT * FROM t")?, r);
    Ok(())
}

#[test]
fn procedural_for_in_snapshot() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("DECLARE s INT64 DEFAULT 0; CREATE TABLE nums(n INT64); INSERT nums VALUES(3),(1),(2); FOR v IN (SELECT n FROM nums ORDER BY n) DO SET s=s*10+v.n; INSERT nums VALUES(v.n+10); END FOR; SELECT s AS total,COUNT(*) AS n FROM nums;")?;
    assert_eq!(r.rows, [vec![Int(123), Int(6)]]);
    assert!(db.query("SELECT v.n").is_err());
    Ok(())
}

#[test]
fn procedural_labeled_control() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("DECLARE n DEFAULT 0; finished: BEGIN count_up: LOOP SET n=n+1; LOOP IF n=3 THEN LEAVE finished; END IF; ITERATE count_up; END LOOP; END LOOP count_up; END finished; SELECT n;")?;
    assert_eq!(r.rows, [vec![Int(3)]]);
    for s in [
        "a: BEGIN CONTINUE a; END a;",
        "a: LOOP a: LOOP BREAK; END LOOP; END LOOP;",
        "BREAK missing;",
    ] {
        assert!(db.script(s).is_err());
    }
    Ok(())
}

#[test]
fn wide_declarations_and_procedure_parameters() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let names = (0..130)
        .map(|n| format!("v{n}"))
        .collect::<Vec<_>>()
        .join(",");
    let params = (0..130)
        .map(|n| format!("a{n} INT64"))
        .collect::<Vec<_>>()
        .join(",");
    let r = db.script(&format!(
        "DECLARE {names} INT64 DEFAULT 1; DECLARE result INT64;
         CREATE PROCEDURE combine({params}, OUT answer INT64)
         BEGIN SET answer=a0+a127+a129; END;
         SET v129=2;
         CALL combine({names},result); SELECT result;"
    ))?;
    assert_eq!(r.rows, [vec![Int(4)]]);
    Ok(())
}
