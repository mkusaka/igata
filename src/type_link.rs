//! Static linking for named type imports in the type-imports text draft.
//! A provider exports named WAT type declarations. Its code is never run.
use super::Res;
use std::collections::BTreeMap;
use wast::lexer::{Lexer, TokenKind};

pub(super) struct Field<'a> {
    pub(super) tokens: Vec<&'a str>,
    start: usize,
    end: usize,
}
pub(super) fn fields(s: &str) -> Res<Vec<Field<'_>>> {
    use TokenKind::{BlockComment, LParen, LineComment, RParen, Whitespace};
    let mut depth = 0usize;
    let mut fields = vec![];
    let mut root = Vec::new();
    let mut start = 0;
    let mut tokens = vec![];
    for tok in Lexer::new(s).iter(0) {
        let t = tok?;
        if matches!(t.kind, Whitespace | BlockComment | LineComment) {
            continue;
        }
        let word = t.src(s);
        if t.kind == LParen {
            depth += 1;
            if depth == 2 {
                start = t.offset;
            }
        }
        if depth < 2 {
            root.push(word);
        }
        if depth >= 2 {
            tokens.push(word)
        }
        if t.kind == RParen {
            if depth == 2 {
                fields.push(Field {
                    tokens: std::mem::take(&mut tokens),
                    start,
                    end: t.offset + 1,
                });
            }
            depth = depth
                .checked_sub(1)
                .ok_or("unexpected closing parenthesis")?;
        }
    }
    if depth != 0 {
        return Err("unclosed type provider".into());
    }
    match root.as_slice() {
        ["(", "module", ")"] => {}
        ["(", "module", id, ")"] if id.starts_with('$') => {}
        _ => return Err("expected one core module".into()),
    }
    Ok(fields)
}
fn string(s: &str) -> Res<String> {
    let t = Lexer::new(s).parse(&mut 0)?.ok_or("missing string")?;
    if t.kind != TokenKind::String {
        return Err("expected a string".into());
    }
    Ok(String::from_utf8(t.string(s).into_owned())?)
}
fn name(s: &str) -> Res<&str> {
    if !s.starts_with('$') {
        return Err("type linker requires named types".into());
    }
    Ok(s)
}
struct Layout<'a> {
    name: &'a str,
    tokens: Vec<&'a str>,
}
// Keep declarations in type-index order even inside explicit recursion groups.
pub(super) fn declarations<'a>(fields: &[Field<'a>]) -> Res<Vec<Vec<&'a str>>> {
    let mut result = vec![];
    for field in fields {
        match field.tokens.as_slice() {
            ["(", "type", ..] => result.push(field.tokens.clone()),
            ["(", "rec", members @ .., ")"] => {
                let mut start = 0;
                let mut depth = 0;
                for (i, token) in members.iter().enumerate() {
                    match *token {
                        "(" => depth += 1,
                        ")" => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        if members.get(start + 1) != Some(&"type") {
                            return Err("expected provider type declaration".into());
                        }
                        result.push(members[start..=i].to_vec());
                        start = i + 1;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(result)
}
fn exports(s: &str) -> Res<BTreeMap<String, Layout<'_>>> {
    let fields = fields(s)?;
    let mut types = BTreeMap::new();
    let mut exports = BTreeMap::new();
    let definitions = declarations(&fields)?;
    for field in &definitions {
        if let ["(", "type", id, rest @ .., ")"] = field.as_slice()
            && types.insert(name(id)?, rest).is_some()
        {
            return Err("duplicate provider type".into());
        }
    }
    for field in &fields {
        if let ["(", "export", key, "(", "type", id, ")", ")"] = field.tokens.as_slice() {
            let body = types.get(name(id)?).ok_or("unknown exported type")?;
            if !matches!(body.get(1), Some(&"struct" | &"array" | &"func"))
                || body.iter().enumerate().any(|(i, t)| {
                    let binding = i > 0 && matches!(body[i - 1], "field" | "param");
                    (t.starts_with('$') && !binding && !types.contains_key(t))
                        || t.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-'))
                })
            {
                return Err("type export requires named provider references".into());
            }
            if exports
                .insert(
                    string(key)?,
                    Layout {
                        name: id,
                        tokens: body.to_vec(),
                    },
                )
                .is_some()
            {
                return Err("duplicate type export".into());
            }
        }
    }
    Ok(exports)
}
pub fn link(source: &str, providers: &BTreeMap<String, String>) -> Res<String> {
    let mut catalog = BTreeMap::new();
    for (name, s) in providers {
        catalog.insert(name, exports(s)?);
    }
    let fields = fields(source)?;
    // Resolve names only inside the provider namespace. A same-spelled
    // consumer declaration cannot satisfy a missing import.
    let mut aliases = BTreeMap::new();
    for (pos, field) in fields.iter().enumerate() {
        if let ["(", "import", module, key, "(", "type", id, ..] = field.tokens.as_slice() {
            let module = string(module)?;
            let def = catalog
                .get(&module)
                .and_then(|x| x.get(&string(key).ok()?))
                .ok_or("unresolved type import")?;
            aliases
                .entry(module)
                .or_insert_with(BTreeMap::new)
                .entry(def.name)
                .or_insert((pos, *id));
        }
    }
    let mut out = String::new();
    let mut at = 0;
    let mut group_end = 0;
    let mut defined = false;
    for (pos, field) in fields.iter().enumerate() {
        defined |= matches!(field.tokens.get(1), Some(&"type" | &"rec"));
        if let [
            "(",
            "import",
            module,
            key,
            "(",
            "type",
            id,
            bound @ ..,
            ")",
            ")",
        ] = field.tokens.as_slice()
        {
            if defined {
                return Err("type imports must precede type definitions".into());
            }
            let ty = name(id)?;
            let constraint = match bound {
                [] => "any",
                ["(", "sub", t, ")"]
                    if matches!(*t, "any" | "eq" | "struct" | "array" | "func") =>
                {
                    *t
                }
                _ => return Err("invalid type import bound".into()),
            };
            let def = catalog
                .get(&string(module)?)
                .and_then(|x| x.get(&string(key).ok()?))
                .ok_or("unresolved type import")?;
            out.push_str(&source[at..field.start]);
            let names = &aliases[&string(module)?];
            let mut body = String::new();
            let inside = pos <= group_end && group_end != 0;
            for (i, &t) in def.tokens.iter().enumerate() {
                let binding = i > 0 && matches!(def.tokens[i - 1], "field" | "param");
                let word = if binding || !t.starts_with('$') {
                    t
                } else if t == def.name {
                    ty
                } else {
                    let &(index, alias) = names.get(t).ok_or("missing provider type dependency")?;
                    group_end = group_end.max(index);
                    alias
                };
                body.push_str(word);
                body.push(' ');
            }
            if !inside && group_end > pos {
                out.push_str("(rec ");
            }
            out.push_str(&format!("(type {ty} {body})"));
            if inside && group_end == pos {
                out.push(')');
            }
            // A synthetic witness function would make out-of-range numeric
            // function references observable. Closed layouts need only this test.
            let kind = def.tokens[1];
            let matches = match constraint {
                "any" | "eq" => matches!(kind, "array" | "struct"),
                _ => kind == constraint,
            };
            if !matches {
                return Err("provider type does not satisfy the import bound".into());
            }
            at = field.end;
        } else if pos < group_end {
            return Err("recursive type imports must be contiguous".into());
        }
    }
    if at == 0 {
        return Err("no named type imports found".into());
    }
    out.push_str(&source[at..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recursion_uses_provider_scopes_and_preserves_field_names() {
        let provider = r#"(module
          (rec (type $node (struct (field $nodes (ref null $nodes))))
               (type $nodes (array (ref null $node))))
          (export "node" (type $node)) (export "list" (type $nodes)))"#;
        let catalog = BTreeMap::from([
            ("p".to_owned(), provider.to_owned()),
            ("other".to_owned(), provider.to_owned()),
        ]);
        let pre = r#"(module (import "p" "node" (type $first (sub struct)))"#;
        let good = link(
            &format!(r#"{pre} (import "p" "list" (type $second (sub array))))"#),
            &catalog,
        )
        .unwrap();
        assert!(good.contains("field $nodes ( ref null $second"));
        assert!(good.contains("ref null $first"));
        wat::parse_str(good).unwrap();
        for rest in [
            r#"(type $nodes (array i32))"#,
            r#"(import "other" "list" (type $nodes))"#,
            r#"(func) (import "p" "list" (type $nodes))"#,
        ] {
            assert!(link(&format!("{pre}{rest})"), &catalog).is_err());
        }
    }
}
