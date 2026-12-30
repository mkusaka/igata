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
// The wrappers are retained verbatim. Their operand determines the
// abstract heap bound, including the shared and private heap distinction.
fn composite<'a>(tokens: &[&'a str]) -> Res<(&'a str, bool)> {
    let mut shared = false;
    for pair in tokens.windows(2) {
        match pair {
            ["(", "shared"] => shared = true,
            ["(", kind @ ("struct" | "array" | "func" | "cont")] => return Ok((kind, shared)),
            ["(", "sub" | "describes" | "descriptor"] => {}
            ["(", _] => break,
            _ => {}
        }
    }
    Err("expected a provider composite type".into())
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
            composite(body)?;
            if body.iter().enumerate().any(|(i, t)| {
                let binding = i > 0 && matches!(body[i - 1], "field" | "param");
                (t.starts_with('$') && !binding && !types.contains_key(t))
                    || t.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-'))
            }) {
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
// A provider may expose an object whose fields refer to private types.
// Discover only the reachable declarations. Do not give these dependencies
// public names that the client can use for another import.
struct Expansion {
    source: String,
    providers: BTreeMap<String, String>,
    hidden: u32,
}
fn private_closure(source: &str, providers: &BTreeMap<String, String>) -> Res<Option<Expansion>> {
    use std::collections::BTreeSet;
    use std::fmt::Write;
    let client = fields(source)?;
    let mut requested = BTreeMap::new();
    let mut at = 0;
    for field in &client {
        if let ["(", "import", module, key, "(", "type", ..] = field.tokens.as_slice() {
            requested
                .entry(string(module)?)
                .or_insert((*module, Vec::new()))
                .1
                .push(string(key)?);
            at = field.end;
        }
    }
    let mut augmented = None;
    let mut prefix = "__igata_private".to_owned();
    while source.contains(&prefix) || providers.values().any(|s| s.contains(&prefix)) {
        prefix.push('_');
    }
    let mut imports = String::new();
    let mut added = 0u32;
    for (module, (literal, keys)) in requested {
        let src = providers.get(&module).ok_or("unknown type provider")?;
        let public = exports(src)?;
        let published = public.values().map(|l| l.name).collect::<BTreeSet<_>>();
        let defs = declarations(&fields(src)?)?;
        let mut layouts = BTreeMap::new();
        for def in &defs {
            if let ["(", "type", id, rest @ .., ")"] = def.as_slice() {
                layouts.insert(*id, rest);
            }
        }
        let mut work = Vec::new();
        for k in keys {
            work.push(public.get(&k).ok_or("unresolved type import")?.name);
        }
        let mut seen = BTreeSet::new();
        let mut extra = String::new();
        while let Some(id) = work.pop() {
            if !seen.insert(id) {
                continue;
            }
            let body = layouts.get(id).ok_or("unknown private provider type")?;
            if !published.contains(id) {
                let alias = format!("{prefix}_{added}");
                if public.contains_key(&alias) {
                    return Err("conflicting private type name".into());
                }
                let (kind, shared) = composite(body)?;
                let bound = if shared {
                    format!("(shared {kind})")
                } else {
                    kind.to_owned()
                };
                write!(extra, r#" (export "{alias}" (type {id}))"#)?;
                write!(
                    imports,
                    r#" (import {literal} "{alias}" (type ${alias} (sub {bound})))"#
                )?;
                added += 1;
            }
            for pair in body.windows(2) {
                if pair[1].starts_with('$') && !matches!(pair[0], "field" | "param") {
                    work.push(pair[1]);
                }
            }
        }
        if !extra.is_empty() {
            let end = Lexer::new(src)
                .iter(0)
                .filter_map(Result::ok)
                .filter(|t| t.kind == TokenKind::RParen)
                .last()
                .ok_or("missing provider end")?
                .offset;
            augmented
                .get_or_insert_with(|| providers.clone())
                .get_mut(&module)
                .unwrap()
                .insert_str(end, &extra);
        }
    }
    let Some(augmented) = augmented else {
        return Ok(None);
    };
    let mut linked = source[..at].to_owned();
    linked.push_str(&imports);
    linked.push_str(&source[at..]);
    Ok(Some(Expansion {
        source: linked,
        providers: augmented,
        hidden: added,
    }))
}

// Supertypes must precede subtypes, even in an explicit recursion group.
// Use the same permutation for the text and binary client index spaces.
#[derive(Default)]
pub(super) struct Relocation {
    public: Vec<u32>,
    hidden: u32,
}
impl Relocation {
    pub(super) fn index(&self, i: u32) -> Option<u32> {
        self.public
            .get(i as usize)
            .copied()
            .or_else(|| i.checked_add(self.hidden))
    }
    pub(super) fn identity(&self) -> bool {
        self.public.is_empty() && self.hidden == 0
    }
}

fn relocate(source: &str, relocation: &Relocation) -> Res<String> {
    // Update numeric operands in the client only. Provider definitions use names.
    if relocation.identity() {
        return Ok(source.to_owned());
    }
    use std::fmt::Write;
    let mut linked = String::with_capacity(source.len());
    let mut prev = [""; 2];
    for token in Lexer::new(source).iter(0) {
        let token = token?;
        let word = token.src(source);
        let index = matches!(
            prev[1],
            "ref"
                | "null"
                | "exact"
                | "ref.null"
                | "type"
                | "sub"
                | "final"
                | "call_ref"
                | "return_call_ref"
                | "cont"
                | "cont.new"
                | "cont.bind"
                | "resume"
                | "resume_throw"
                | "resume_throw_ref"
                | "ref.get_desc"
                | "descriptor"
                | "describes"
                | "switch"
                | "ref.freeze"
        ) || prev[1].starts_with("struct.")
            || prev[1].starts_with("array.")
            || (matches!(prev[1], "seqcst" | "acqrel")
                && (prev[0].starts_with("struct.atomic.") || prev[0].starts_with("array.atomic.")))
            || matches!(
                prev[0],
                "array.copy" | "array.new_array" | "cont.bind" | "ref.freeze"
            );
        if index && matches!(token.kind, TokenKind::Integer(_)) {
            let n = word.replace('_', "");
            let i = if let Some(h) = n.strip_prefix("0x") {
                u32::from_str_radix(h, 16)?
            } else {
                n.parse()?
            };
            write!(
                linked,
                "{}",
                relocation.index(i).ok_or("type index overflow")?
            )?;
        } else {
            linked.push_str(word);
        }
        if !matches!(
            token.kind,
            TokenKind::Whitespace | TokenKind::BlockComment | TokenKind::LineComment
        ) {
            prev = [prev[1], word];
        }
    }

    Ok(linked)
}
pub(super) fn expand(
    source: &str,
    providers: &BTreeMap<String, String>,
) -> Res<(String, Relocation)> {
    if let Some(expanded) = private_closure(source, providers)? {
        link_named(&expanded.source, &expanded.providers, expanded.hidden)
    } else {
        link_named(source, providers, 0)
    }
}
pub fn link(source: &str, providers: &BTreeMap<String, String>) -> Res<String> {
    Ok(expand(source, providers)?.0)
}

fn link_named(
    source: &str,
    providers: &BTreeMap<String, String>,
    hidden: u32,
) -> Res<(String, Relocation)> {
    let mut catalog = BTreeMap::new();
    for (name, s) in providers {
        catalog.insert(name, exports(s)?);
    }
    let mut fields = fields(source)?;
    let mut imports = Vec::new();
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
            let parent = match def.tokens.as_slice() {
                ["(", "sub", "final", parent, ..] | ["(", "sub", parent, ..]
                    if parent.starts_with('$') =>
                {
                    Some(*parent)
                }
                _ => None,
            };
            let index = imports.len();
            imports.push((pos, module.clone(), parent));
            aliases
                .entry(module)
                .or_insert_with(BTreeMap::new)
                .entry(def.name)
                .or_insert((index, *id));
        }
    }
    let mut order = Vec::with_capacity(imports.len());
    let mut state = vec![0; imports.len()];
    let mut chain = Vec::new();
    // Iterative traversal also works on deep or cyclic provider input.
    for start in 0..imports.len() {
        let mut next = Some(start);
        while let Some(index) = next {
            match state[index] {
                1 => return Err("cyclic provider supertype".into()),
                2 => break,
                _ => {}
            }
            chain.push(index);
            state[index] = 1;
            let (_, module, parent) = &imports[index];
            next = parent.and_then(|id| aliases[module].get(id).map(|a| a.0));
        }
        for i in chain.drain(..).rev() {
            order.push(i);
            state[i] = 2;
        }
    }
    let mut indices = vec![0; imports.len()];
    let mut arranged = Vec::with_capacity(order.len());
    for (dest, &src) in order.iter().enumerate() {
        indices[src] = u32::try_from(dest)?;
        arranged.push(std::mem::take(&mut fields[imports[src].0].tokens));
    }
    for ((pos, _, _), tokens) in imports.iter().zip(arranged) {
        fields[*pos].tokens = tokens;
    }
    for map in aliases.values_mut() {
        for (pos, _) in map.values_mut() {
            *pos = imports[indices[*pos] as usize].0;
        }
    }
    indices.truncate(indices.len() - hidden as usize);
    if hidden == 0 && indices.iter().enumerate().all(|(i, &v)| v as usize == i) {
        indices.clear();
    }
    let relocation = Relocation {
        public: indices,
        hidden,
    };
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
            let (constraint, shared_bound) = match bound {
                [] => ("any", false),
                ["(", "sub", t, ")"] => (*t, false),
                ["(", "sub", "(", "shared", t, ")", ")"] => (*t, true),
                _ => return Err("invalid type import bound".into()),
            };
            if !matches!(
                constraint,
                "any" | "eq" | "struct" | "array" | "func" | "cont"
            ) {
                return Err("invalid type import bound".into());
            }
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
            let (kind, shared) = composite(&def.tokens)?;
            let matches = match constraint {
                "any" | "eq" => matches!(kind, "array" | "struct"),
                _ => kind == constraint,
            };
            if !matches || shared_bound != shared {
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
    Ok((relocate(&out, &relocation)?, relocation))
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
