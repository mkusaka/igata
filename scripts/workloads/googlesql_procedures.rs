//! Stored SQL procedures parsed by the guest. Callee names and parameters
//! are isolated, while tables, transactions and the step budget are shared.
use super::*;

pub(super) struct Definition<'s> {
    name: String,
    parameters: Vec<(String, &'s str, u64)>,
    body: Option<&'s str>,
    replace: bool,
    conditional: bool,
}
pub(super) struct Actual<'s> {
    name: Option<String>,
    sql: &'s str,
    target: Option<String>,
}

impl Analyzer {
    fn procedure_name(&mut self, path: &[u8]) -> ResultOf<String> {
        let names = self.script_names(path)?;
        if names.is_empty() {
            return Err("missing procedure name".into());
        }
        Ok(names.join("."))
    }
    pub(super) fn procedure_drop(&mut self, n: &[u8]) -> ResultOf<Definition<'static>> {
        let path = self.read("w_181_4", n)?;
        Ok(Definition {
            name: self.procedure_name(&path)?,
            parameters: vec![],
            body: None,
            replace: false,
            conditional: self.num("w_181_3", n)? != 0,
        })
    }
    pub(super) fn procedure_definition<'s>(
        &mut self,
        sql: &'s str,
        n: &[u8],
    ) -> ResultOf<Definition<'s>> {
        let path = self.read("w_137_7", n)?;
        let name = self.procedure_name(&path)?;
        for method in ["w_137_6", "w_137_8", "w_137_11"] {
            if !self.read(method, n)?.is_empty() {
                return Err("unsupported external procedure option".into());
            }
        }
        let params = self.read("w_137_9", n)?;
        let mut parameters = vec![];
        let mut names = BTreeSet::new();
        for p in self.ast_children(&params)? {
            let id = self.read("w_223_6", &p)?;
            if id.is_empty() || !self.read("w_223_4", &p)?.is_empty() {
                return Err("expected named procedure parameter without default".into());
            }
            let key = string(&self.read("w_323_1", &id)?)?.to_ascii_lowercase();
            if !names.insert(key.clone()) {
                return Err("duplicate procedure parameter".into());
            }
            let ty = self
                .child_span(sql, &p, "w_223_12")?
                .ok_or("expected scalar or array parameter")?;
            parameters.push((key, ty, self.num("w_223_7", &p)?));
        }
        let body = self
            .child_span(sql, n, "w_137_3")?
            .ok_or("SQL procedure body required")?;
        Ok(Definition {
            name,
            parameters,
            body: Some(body),
            replace: self.num("w_146_4", n)? != 0,
            conditional: self.num("w_146_3", n)? != 0,
        })
    }
    pub(super) fn procedure_call<'s>(&mut self, sql: &'s str, n: &[u8]) -> ResultOf<Statement<'s>> {
        let path = self.read("w_92_1", n)?;
        let name = self.procedure_name(&path)?;
        let mut args = vec![];
        let mut named = false;
        for arg in self.ast_children(n)?.into_iter().skip(1) {
            let children = self.ast_children(&arg)?;
            let [expr] = children.as_slice() else {
                return Err("expected procedure argument".into());
            };
            let (key, expr) = if string(&self.read("w_380_7", expr)?)? == "NamedArgument" {
                let children = self.ast_children(expr)?;
                let [id, value] = children.as_slice() else {
                    return Err("invalid named argument".into());
                };
                named = true;
                (
                    Some(string(&self.read("w_323_1", id)?)?.to_ascii_lowercase()),
                    value.clone(),
                )
            } else {
                if named {
                    return Err("positional argument after named argument".into());
                }
                (None, expr.clone())
            };
            let target = if string(&self.read("w_380_7", &expr)?)? == "PathExpression" {
                let names = self.script_names(&expr)?;
                if names.len() == 1 {
                    names.into_iter().next()
                } else {
                    None
                }
            } else {
                None
            };
            args.push(Actual {
                name: key,
                sql: self.span(sql, &expr)?,
                target,
            });
        }
        Ok(Statement::Call(name, args))
    }
}

impl Database {
    pub(in super::super) fn procedure_statement(
        &mut self,
        sql: &str,
        params: &[Parameter],
    ) -> ResultOf<Option<Option<ResultSet>>> {
        // Avoid a second parse for ordinary inserts, updates and schema changes.
        if !sql
            .as_bytes()
            .windows(4)
            .any(|w| w.eq_ignore_ascii_case(b"CALL") || w.eq_ignore_ascii_case(b"PROC"))
        {
            return Ok(None);
        }
        match self.analyzer.script(sql)?.as_slice() {
            [Statement::Define(_)] => {
                self.script_with(sql, params)?;
                Ok(Some(None))
            }
            [Statement::Call(..)] => Ok(Some(Some(self.script_with(sql, params)?))),
            _ => Ok(None),
        }
    }
}

impl Script<'_> {
    pub(super) fn define_procedure(&mut self, d: &Definition<'_>) -> ResultOf<()> {
        if matches!(self.transaction, Some((_, _, _, true))) {
            return Err("write in read-only transaction".into());
        }
        self.last = Some(affected(0));
        let existing = self.db.routines.procedures.contains_key(&d.name);
        let Some(body) = d.body else {
            if !existing && !d.conditional {
                return Err(format!("unknown procedure {}", d.name));
            }
            self.db.routines.procedures.remove(&d.name);
            return Ok(());
        };
        if existing && !d.replace {
            if d.conditional {
                return Ok(());
            }
            return Err(format!("procedure {} already exists", d.name));
        }
        check_labels(&self.db.analyzer.script(body)?, &mut vec![])?;
        let mut parameters = vec![];
        let mut resolved = BTreeMap::new();
        for (key, ty, mode) in &d.parameters {
            let kind = if let Some(kind) = resolved.get(ty) {
                *kind
            } else {
                let kind = self
                    .db
                    .analyzer
                    .script_type(&format!("CAST(NULL AS {ty})"), &[])?;
                resolved.insert(*ty, kind);
                kind
            };
            parameters.push((key.clone(), kind, *mode));
        }
        self.db.routines.procedures.insert(
            d.name.clone(),
            Rc::new(Procedure {
                parameters,
                body: Rc::from(body),
            }),
        );
        Ok(())
    }
    pub(super) fn call_procedure(&mut self, name: &str, args: &[Actual<'_>]) -> ResultOf<()> {
        if self.call_depth >= 16 {
            return Err("procedure depth limit exceeded".into());
        }
        let proc = self
            .db
            .routines
            .procedures
            .get(name)
            .cloned()
            .ok_or_else(|| format!("unknown procedure {name}"))?;
        if args.len() != proc.parameters.len() {
            return Err("procedure argument count mismatch".into());
        }
        let mut inputs = vec![];
        let mut targets = vec![];
        let mut bound = BTreeSet::new();
        for (i, arg) in args.iter().enumerate() {
            let (key, ty, mode) = if let Some(name) = &arg.name {
                proc.parameters
                    .iter()
                    .find(|(k, _, _)| k == name)
                    .ok_or("unknown named procedure argument")?
            } else {
                &proc.parameters[i]
            };
            if !bound.insert(key) {
                return Err("duplicate procedure argument".into());
            }
            if *mode >= 3 {
                let target = arg
                    .target
                    .as_ref()
                    .ok_or("OUT argument must be a variable")?;
                if !self.variables.iter().any(|(k, t, _)| {
                    k == target && matches!(t,VariableType::Regular(ty2) if ty==ty2)
                }) {
                    return Err("OUT variable type mismatch".into());
                }
                if targets.iter().any(|(_, n)| n == target) {
                    return Err("duplicate OUT variable".into());
                }
                targets.push((i, target.clone()));
            }
            let value = if *mode == 3 {
                Null
            } else {
                self.db.evaluate(arg.sql, self.parameters)?
            };
            if !ty.accepts(&value) {
                return Err("procedure argument type mismatch".into());
            }
            self.bindings
                .bytes(key.len() + std::mem::size_of::<Value>())?;
            self.bindings.payload(&value)?;
            inputs.push((key.clone(), VariableType::Regular(*ty), value));
        }
        let statements = self.db.analyzer.script(&proc.body)?;
        let outer = std::mem::replace(&mut self.variables, inputs);
        let parameters = std::mem::take(&mut self.parameters);
        let message = self.message.take();
        self.call_depth += 1;
        self.last = None;
        let result = self.reload().and_then(|()| self.block(&statements));
        self.call_depth -= 1;
        let locals = std::mem::replace(&mut self.variables, outer);
        self.parameters = parameters;
        self.message = message;
        self.reload()?;
        match result? {
            Flow::Next | Flow::Return => {}
            _ => return Err("procedure escaped loop control".into()),
        }
        let (names, values) = targets
            .into_iter()
            .map(|(i, name)| (name, locals[i].2.clone()))
            .unzip::<_, _, Vec<_>, Vec<_>>();
        self.assign(&names, values)?;
        self.last.get_or_insert_with(|| affected(0));
        Ok(())
    }
}

#[test]
fn procedure_in_out_and_nested() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE PROCEDURE inc(INOUT x INT64) BEGIN SET x=x+1; END")?;
    db.execute("CREATE PROCEDURE calc(input INT64, OUT result INT64) BEGIN DECLARE tmp DEFAULT input; CALL inc(tmp); SET result=tmp*2; END")?;
    let r=db.script("DECLARE s INT64; DECLARE tmp INT64 DEFAULT 99; CALL calc(result=>s,input=>3);SELECT s,tmp;")?;
    assert_eq!(r.rows, [vec![Int(8), Int(99)]]);
    assert!(db.script("CALL inc(4);").is_err());
    assert!(db.script("CALL calc(3,unknown);").is_err());
    db.execute("DROP PROCEDURE inc")?;
    assert!(db.execute("CALL inc(1)").is_err());
    Ok(())
}
#[test]
fn procedure_catalog_and_transaction() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE PROCEDURE log_it(i INT64) BEGIN INSERT t VALUES(i); END; CREATE TABLE t(x INT64); BEGIN TRANSACTION; CALL log_it(7); ROLLBACK; CALL log_it(8);SELECT * FROM t;")?;
    assert_eq!(r.rows, [vec![Int(8)]]);
    let r=db.script("DECLARE v INT64 DEFAULT 10; CREATE OR REPLACE PROCEDURE log_it(INOUT i INT64) BEGIN SET i=42; RAISE USING MESSAGE='bad'; END; BEGIN CALL log_it(v); EXCEPTION WHEN ERROR THEN SELECT v,@@error.message; END;")?;
    assert_eq!(r.rows, [vec![Int(10), Text("bad".into())]]);
    Ok(())
}
