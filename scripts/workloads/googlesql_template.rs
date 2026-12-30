//! The guest exposes templated function declarations, but its native
//! TemplatedSQLFunction constructor is absent from the Wasm ABI. Bind
//! arguments once per call inside a singleton relation before analysis.
//! Only guest AST spans are rewritten. Bound values never enter SQL text.
use super::*;
pub(super) struct Template {
    code: String,
    args: Vec<(String, Option<String>)>,
    result: Option<String>,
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
        self.templates
            .insert(name.to_ascii_lowercase(), Template { code, args, result });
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
            bindings.push(format!("{} AS `{}`", typed(expr, ty), escaped));
        }
        let t = &self.templates[&name];
        if seen.len() != t.args.len() {
            return Err("missing template argument".into());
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
                    if string(&a.read("w_380_7", &node)?)? == "FunctionCall"
                        && let Some(expanded) = a.template_call(&text, &node)?
                    {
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
