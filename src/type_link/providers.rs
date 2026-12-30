//! Resolve type forwarding without instantiating provider modules. All
//! declarations enter one synthetic namespace, so two paths to the same
//! private declaration retain one identity. Value imports are irrelevant.
use super::*;
use std::collections::BTreeSet;
use std::fmt::Write;
type Key = (String, String);
#[derive(Clone, Copy)]
struct Target {
    index: Option<usize>,
    heap: Abstract,
}
enum Export {
    Local(Key),
    Abstract(Abstract),
}
#[derive(Default)]
struct Catalog<'a> {
    declarations: Vec<(Key, Vec<&'a str>)>,
    resolved: BTreeMap<Key, Target>,
    imports: BTreeMap<Key, (Key, Abstract)>,
    exports: BTreeMap<Key, Export>,
}
impl<'a> Catalog<'a> {
    fn publish(&mut self, module: &str, key: &str, target: Export) -> Res<()> {
        if self
            .exports
            .insert((module.to_owned(), string(key)?), target)
            .is_some()
        {
            return Err("duplicate type export".into());
        }
        Ok(())
    }
    fn read(&mut self, module: &str, text: &'a str) -> Res<()> {
        let fields = fields(text)?;
        let local = |id: &str| (module.to_owned(), id.to_owned());
        for field in &fields {
            match field.tokens.as_slice() {
                [
                    "(",
                    "import",
                    owner,
                    key,
                    "(",
                    "type",
                    id,
                    bound @ ..,
                    ")",
                    ")",
                ] => {
                    let target = (string(owner)?, string(key)?);
                    if self
                        .imports
                        .insert(local(name(id)?), (target, Abstract::bound(bound)?))
                        .is_some()
                    {
                        return Err("duplicate provider import".into());
                    }
                }
                ["(", "export", key, "(", "type", ty @ .., ")", ")"] => {
                    let target = match ty {
                        [id] if id.starts_with('$') => Export::Local(local(id)),
                        _ => Export::Abstract(Abstract::parse(ty)?),
                    };
                    self.publish(module, key, target)?;
                }
                _ => {}
            }
        }
        for def in declarations(&fields)? {
            let ["(", "type", id, rest @ .., ")"] = def.as_slice() else {
                return Err("expected provider definition".into());
            };
            let key = local(name(id)?);
            let mut body = rest;
            while let ["(", "export", public, ")", tail @ ..] = body {
                self.publish(module, public, Export::Local(key.clone()))?;
                body = tail;
            }
            let (kind, shared) = composite(body)?;
            let heap = Abstract {
                shared,
                ..Abstract::parse(&[kind])?
            };
            let target = Target {
                index: Some(self.declarations.len()),
                heap,
            };
            if self.imports.contains_key(&key)
                || self.resolved.insert(key.clone(), target).is_some()
            {
                return Err("duplicate provider type".into());
            }
            self.declarations.push((key, body.to_vec()));
        }
        Ok(())
    }
    fn resolve(&mut self, mut key: Key) -> Res<Target> {
        let mut seen = BTreeSet::new();
        let mut chain = Vec::new();
        // Follow re-exports iteratively. A cycle without a definition has
        // no representation. A recursive field graph terminates at a type.
        let target = loop {
            if let Some(&target) = self.resolved.get(&key) {
                break target;
            }
            if !seen.insert(key.clone()) {
                return Err("circular type re-export".into());
            }
            let (import, bound) = self
                .imports
                .get(&key)
                .ok_or("unknown provider dependency")?;
            chain.push((key, *bound));
            match self
                .exports
                .get(import)
                .ok_or("unresolved forwarded type")?
            {
                Export::Local(next) => key = next.clone(),
                Export::Abstract(heap) => {
                    break Target {
                        index: None,
                        heap: *heap,
                    };
                }
            }
        };
        for (key, bound) in chain {
            if !bound.admits(target.heap) {
                return Err("provider type does not satisfy the forwarding import bound".into());
            }
            self.resolved.insert(key, target);
        }
        Ok(target)
    }
    fn export(&self, key: &Key) -> Res<Target> {
        match self.exports.get(key).ok_or("unresolved type import")? {
            Export::Local(id) => self
                .resolved
                .get(id)
                .copied()
                .ok_or_else(|| "unknown exported type".into()),
            Export::Abstract(heap) => Ok(Target {
                index: None,
                heap: *heap,
            }),
        }
    }
    fn emit(&self, source: &str) -> Res<(String, BTreeMap<String, String>)> {
        let mut provider = String::from("(module ");
        for (index, ((module, id), body)) in self.declarations.iter().enumerate() {
            write!(provider, "(type $p{index} ")?;
            if let ["(", "private", values @ .., ")"] = body.as_slice() {
                for &name in values {
                    if name.starts_with('$')
                        && !self
                            .resolved
                            .contains_key(&(module.clone(), name.to_owned()))
                    {
                        return Err("unknown private payload type".into());
                    }
                }
                crate::private::payload(values)?;
                write!(provider, r#"(igata.opaque "{}"))"#, origin(module, id))?;
                continue;
            }
            let mut prev = "";
            for &t in body {
                if t.starts_with('$') && !matches!(prev, "field" | "param") {
                    let target = self
                        .resolved
                        .get(&(module.clone(), t.to_owned()))
                        .ok_or("unknown provider dependency")?;
                    if let Some(i) = target.index {
                        write!(provider, "$p{i} ")?;
                    } else if matches!(prev, "ref" | "null") {
                        write!(provider, "{} ", target.heap)?;
                    } else {
                        return Err("abstract type requires a heap operand".into());
                    }
                } else {
                    if t.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-')) {
                        return Err("type export requires named provider references".into());
                    }
                    write!(provider, "{t} ")?;
                }
                prev = t;
            }
            provider.push(')');
        }
        let mut client = String::new();
        let mut at = 0;
        for (n, field) in fields(source)?.iter().enumerate() {
            if let ["(", "import", module, key, "(", "type", ..] = field.tokens.as_slice() {
                let target = self.export(&(string(module)?, string(key)?))?;
                let ty = target
                    .index
                    .map(|i| format!("$p{i}"))
                    .unwrap_or_else(|| target.heap.to_string());
                write!(provider, r#" (export "{n}" (type {ty}))"#)?;
                client.push_str(&source[at..field.start]);
                write!(
                    client,
                    r#"(import "linked" "{n}" {}"#,
                    field.tokens[4..].join(" ")
                )?;
                at = field.end;
            }
        }
        provider.push(')');
        client.push_str(&source[at..]);
        Ok((client, BTreeMap::from([("linked".into(), provider)])))
    }
}

pub(super) fn expand(
    source: &str,
    providers: &BTreeMap<String, String>,
) -> Res<Option<(String, Relocation)>> {
    if !providers.values().any(|s| s.contains("import")) {
        return Ok(None);
    }
    let mut work = Vec::new();
    let scan = |text: &str, work: &mut Vec<String>| -> Res<bool> {
        let before = work.len();
        for field in fields(text)? {
            if let ["(", "import", module, _, "(", "type", ..] = field.tokens.as_slice() {
                work.push(string(module)?);
            }
        }
        Ok(work.len() != before)
    };
    scan(source, &mut work)?;
    let mut seen = BTreeSet::new();
    let mut nested = false;
    while let Some(module) = work.pop() {
        if seen.insert(module.clone()) {
            let provider = providers.get(&module).ok_or("unknown type provider")?;
            nested |= scan(provider, &mut work)?;
        }
    }
    if !nested {
        return Ok(None);
    }
    let mut catalog = Catalog::default();
    for module in seen {
        catalog.read(&module, &providers[&module])?;
    }
    for key in catalog.imports.keys().cloned().collect::<Vec<_>>() {
        catalog.resolve(key)?;
    }
    let (client, providers) = catalog.emit(source)?;
    Ok(Some(super::expand_local(&client, &providers)?))
}
