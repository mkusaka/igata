//! The guest exposes templated function declarations, but its native
//! TemplatedSQLFunction constructor is absent from the Wasm ABI. Bind
//! scalar arguments inside a singleton relation. Aggregate arguments
//! stay in the current group so the guest can resolve aggregate scope.
//! Only guest AST spans are rewritten. Bound values never enter SQL text.
use super::*;
pub(super) struct Template {
    code: String,
    defaults: Vec<Option<String>>,
    args: Vec<(String, Option<String>)>,
    result: Option<String>,
    // Each range addresses the first identifier of a formal argument
    // reference, never the name of a function or a string literal.
    references: Option<Vec<(std::ops::Range<usize>, usize)>>,
}

fn typed(expr: &str, ty: &Option<String>) -> String {
    match ty {
        Some(name) => format!("CAST(({expr}) AS {name})"),
        None => format!("({expr})"),
    }
}

impl Analyzer {
    fn template_type(&mut self, ty: &[u8]) -> ResultOf<String> {
        string(&self.read("w_1559_89", &argument(ty.to_vec(), 1))?)
    }
    pub(super) fn register_template(
        &mut self,
        name: &str,
        stmt: &[u8],
        signature: &[u8],
        aggregate: bool,
        sql: &str,
    ) -> ResultOf<()> {
        let code = string(&self.read("w_961_19", stmt)?)?;
        let result = if self.num("w_961_28", stmt)? != 0 {
            let ty = self.read("w_961_48", stmt)?;
            Some(self.template_type(&ty)?)
        } else {
            None
        };
        let params = self.list("w_708_38", signature)?;
        let names = std::mem::take(&mut self.arguments);
        if params.len() != names.len() || code.is_empty() {
            return Err("invalid template signature".into());
        }
        let root = self.parse_script(sql, |a, list| a.graph_node(sql, list, 0))?;
        let ast = root
            .get("CreateFunctionStatement")?
            .get("FunctionDeclaration")?
            .get("FunctionParameters")?;
        let defaults = ast
            .children
            .iter()
            .map(|p| {
                p.children
                    .get(2)
                    .filter(|v| v.kind != "FunctionParameterOptions")
                    .map(|v| v.span.to_owned())
            })
            .collect::<Vec<_>>();
        let mut args = vec![];
        for (n, p) in names.into_iter().zip(params) {
            let ty = match self.num("w_701_39", &p)? {
                9 => None,
                1 => {
                    let t = self.read("w_701_54", &p)?;
                    Some(self.template_type(&t)?)
                }
                _ => return Err("unsupported template argument kind".into()),
            };
            args.push((n, ty));
        }
        let references = if aggregate {
            let text = format!("SELECT {code}");
            Some(self.parse_script(&text, |a, list| {
                let mut pending = vec![list.to_vec()];
                let mut refs = vec![];
                while let Some(node) = pending.pop() {
                    let kind = string(&a.read("w_380_7", &node)?)?;
                    if kind == "PathExpression" {
                        let id = a.read("w_399_3", &node)?;
                        let key = string(&a.read("w_323_1", &id)?)?;
                        if let Some(i) = args.iter().position(|(n, _)| n.eq_ignore_ascii_case(&key))
                        {
                            let token = a.span(&text, &id)?;
                            let start =
                                token.as_ptr() as usize - text.as_ptr() as usize - "SELECT ".len();
                            refs.push((start..start + token.len(), i));
                        }
                        continue;
                    }
                    let children = a.ast_children(&node)?;
                    pending.extend(
                        children
                            .into_iter()
                            .skip(usize::from(kind == "FunctionCall")),
                    );
                }
                refs.sort_by_key(|(range, _)| range.start);
                Ok(refs)
            })?)
        } else {
            None
        };
        self.templates.insert(
            name.to_ascii_lowercase(),
            Template {
                code,
                defaults,
                args,
                result,
                references,
            },
        );
        Ok(())
    }

    fn template_call(&mut self, sql: &str, node: &[u8]) -> ResultOf<Option<String>> {
        let path = self.read("w_221_7", node)?;
        if self.num("w_399_6", &path)? != 1 {
            return Ok(None);
        }
        let first = self.read("w_399_3", &path)?;
        let name = string(&self.read("w_323_1", &first)?)?.to_ascii_lowercase();
        if !self.templates.contains_key(&name) {
            return Ok(None);
        }
        if self.num("w_221_0", node)? != 0 {
            return Err("unexpected template call modifier".into());
        }
        let arguments = self.ast_children(node)?;
        let mut bindings = vec![];
        let mut arguments_by_position = BTreeMap::new();
        let mut named = false;
        let mut seen = BTreeSet::new();
        for (i, arg) in arguments.iter().skip(1).enumerate() {
            let (key, value) = if string(&self.read("w_380_7", arg)?)? == "NamedArgument" {
                named = true;
                let id = self.read("w_377_1", arg)?;
                (
                    Some(string(&self.read("w_323_1", &id)?)?),
                    self.read("w_377_0", arg)?,
                )
            } else {
                if named {
                    return Err("positional argument after named argument".into());
                }
                (None, arg.clone())
            };
            let expr = self.span(sql, &value)?;
            let args = &self.templates[&name].args;
            let pos = match key {
                Some(k) => args
                    .iter()
                    .position(|(n, _)| n.eq_ignore_ascii_case(&k))
                    .ok_or("unknown template argument")?,
                None => i,
            };
            if !seen.insert(pos) {
                return Err("duplicate template argument".into());
            }
            let (n, ty) = args.get(pos).ok_or("too many template arguments")?;
            let escaped = n.replace('\\', "\\\\").replace('`', "\\`");
            let value = typed(expr, ty);
            if self.templates[&name].references.is_some() {
                arguments_by_position.insert(pos, value);
            } else {
                bindings.push(format!("{} AS `{}`", value, escaped));
            }
        }
        let t = &self.templates[&name];
        for (i, (n, ty)) in t.args.iter().enumerate() {
            if seen.contains(&i) {
                continue;
            }
            let expr = t
                .defaults
                .get(i)
                .and_then(Option::as_deref)
                .ok_or("missing template argument")?;
            let value = typed(expr, ty);
            if t.references.is_some() {
                arguments_by_position.insert(i, value);
            } else {
                bindings.push(format!("{value} AS {}", graph::quote(n)))
            }
        }
        if let Some(refs) = &t.references {
            let mut body = String::new();
            let mut at = 0;
            for (range, i) in refs {
                let value = &arguments_by_position[i];
                if body.len() + value.len() > 1 << 20 {
                    return Err("expanded SQL exceeds 1 MiB".into());
                }
                body.push_str(
                    t.code
                        .get(at..range.start)
                        .ok_or("invalid template reference")?,
                );
                body.push_str(value);
                at = range.end;
            }
            body.push_str(t.code.get(at..).ok_or("invalid template range")?);
            return Ok(Some(typed(&body, &t.result)));
        }
        Ok(Some(format!(
            "(SELECT {} FROM UNNEST([STRUCT({})]))",
            typed(&t.code, &t.result),
            bindings.join(",")
        )))
    }

    pub(super) fn expand_templates(&mut self, sql: &str, expr: bool) -> ResultOf<String> {
        let prefix = if expr { "SELECT " } else { "" };
        let mut text = format!("{prefix}{sql}");
        for _ in 0..=16 {
            let replacements = self.parse_script(&text, |a, list| {
                let mut pending = vec![list.to_vec()];
                let mut changes = vec![];
                let mut size = text.len();
                while let Some(node) = pending.pop() {
                    let kind = string(&a.read("w_380_7", &node)?)?;
                    let expansion = match kind.as_str() {
                        "FunctionCall" => a.template_call(&text, &node)?,
                        "TVF" => a.expand_tvf(&text, &node)?,
                        _ => None,
                    };
                    if let Some(expanded) = expansion {
                        let call = a.span(&text, &node)?;
                        let start = call.as_ptr() as usize - text.as_ptr() as usize;
                        size = size - call.len() + expanded.len();
                        if size > 1 << 20 {
                            return Err("expanded SQL exceeds 1 MiB".into());
                        }
                        changes.push((start..start + call.len(), expanded));
                        continue;
                    }
                    pending.extend(a.ast_children(&node)?);
                }
                Ok(changes)
            })?;
            if replacements.is_empty() {
                return Ok(text.split_off(prefix.len()));
            }
            let mut end = text.len();
            for (range, replacement) in replacements {
                if range.end > end {
                    return Err("overlapping template spans".into());
                }
                end = range.start;
                text.replace_range(range, &replacement);
            }
        }
        Err("template expansion depth exceeds 16".into())
    }
}

#[test]
fn template_mixed_types_and_scopes() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TEMP FUNCTION twice(x ANY TYPE) AS (x+x);CREATE TEMP FUNCTION pair(x ANY TYPE,y ANY TYPE) AS (STRUCT(x AS a,y AS b)); SELECT twice(n) AS a,pair('key',twice(n)).b AS b FROM UNNEST([2,3]) n ORDER BY a;")?;
    assert_eq!(r.rows, [vec![Int(4), Int(4)], vec![Int(6), Int(6)]]);
    assert_eq!(
        db.evaluate(
            "twice(twice(?))",
            &[Parameter::positional(Type::Double, number(1.5)?)]
        )?,
        number(6.0)?
    );
    Ok(())
}
#[test]
fn template_declared_types_and_named_args() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TEMP FUNCTION len(x ANY TYPE,extra INT64) RETURNS INT64 AS (ARRAY_LENGTH(x)+extra);SELECT len(extra=>3,x=>['a','b']) AS n;")?;
    assert_eq!(r.rows, [vec![Int(5)]]);
    for sql in [
        "SELECT len([])",
        "SELECT len([1],x=>[2])",
        "SELECT len(9,3)",
    ] {
        assert!(db.query(sql).is_err(), "{sql}")
    }
    Ok(())
}

#[test]
fn template_aggregates_share_group_scope() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.execute("CREATE TEMP AGGREGATE FUNCTION spread(x ANY TYPE) AS (MAX(x)-MIN(x))")?;
    let r = db.query(
        "SELECT MOD(n,2) AS k, spread(n+1) FROM UNNEST([1,2,3,4,6]) n GROUP BY k ORDER BY k",
    )?;
    assert_eq!(r.rows, [vec![Int(0), Int(4)], vec![Int(1), Int(2)]]);
    assert_eq!(
        db.query("SELECT spread(x) FROM UNNEST(ARRAY<INT64>[]) x")?
            .rows,
        [vec![Null]]
    );
    assert_eq!(
        db.query("SELECT spread(x) FROM UNNEST([1.5,2.0]) x")?.rows,
        [vec![number(0.5)?]]
    );
    db.execute(
        "CREATE TEMP AGGREGATE FUNCTION show_x(x ANY TYPE) AS (CONCAT('x',CAST(MAX(x) AS STRING)))",
    )?;
    assert_eq!(
        db.query("SELECT show_x(x=>n) FROM UNNEST([1,3]) n")?.rows,
        [vec![Text("x3".into())]]
    );
    Ok(())
}

#[test]
fn template_default_arguments_and_struct_access() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    db.script(
        "CREATE TEMP FUNCTION plus_n(x INT64,y INT64 DEFAULT 5) AS (x+y);
    CREATE TEMP FUNCTION generic_plus(x ANY TYPE,y INT64 DEFAULT 4) AS (x+y);
    CREATE TABLE FUNCTION with_default(x ANY TYPE,n INT64 DEFAULT 3) AS (SELECT x+n AS v);",
    )?;
    let r = db
        .query("SELECT plus_n(1),generic_plus(1),generic_plus(y=>2,x=>8),v FROM with_default(1)")?;
    assert_eq!(r.rows, [vec![Int(6), Int(5), Int(10), Int(4)]]);
    let r = db.query(
        "SELECT STRUCT(1 AS a,2 AS b)[OFFSET(1)],STRUCT<a INT64,b INT64>{a:1,b:2}[ORDINAL(1)]",
    )?;
    assert_eq!(r.rows, [vec![Int(2), Int(1)]]);
    Ok(())
}
