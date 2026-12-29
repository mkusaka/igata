//! Static linking for named type imports in the type-imports text draft.
//! A provider exports closed WAT type declarations. Its code is never run.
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
fn exports(s: &str) -> Res<BTreeMap<String, Layout<'_>>> {
    let fields = fields(s)?;
    let mut types = BTreeMap::new();
    let mut exports = BTreeMap::new();
    for field in &fields {
        if let ["(", "type", id, rest @ .., ")"] = field.tokens.as_slice()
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
                    (t.starts_with('$') && t != id && !binding)
                        || t.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-'))
                })
            {
                return Err(
                    "type export requires a closed layout with named self references".into(),
                );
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
    let mut out = String::new();
    let mut at = 0;
    let mut defined = false;
    for field in fields(source)? {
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
            let body = def
                .tokens
                .iter()
                .enumerate()
                .map(|(i, &t)| {
                    let binding = i > 0 && matches!(def.tokens[i - 1], "field" | "param");
                    if !binding && t == def.name { ty } else { t }
                })
                .collect::<Vec<_>>()
                .join(" ");
            out.push_str(&format!("(type {ty} {body})"));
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
        }
    }
    if at == 0 {
        return Err("no named type imports found".into());
    }
    out.push_str(&source[at..]);
    Ok(out)
}
