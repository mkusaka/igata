//! Ordered initialization for the frozen-values text experiment.
//! Turn phase boundaries into calls in one private core start function.
//! Direct edges are checked statically. Indirect targets guard their own
//! entry, including tail calls and targets read from mutable tables.
use super::Res;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

fn split<'a>(tokens: &[&'a str]) -> Res<(u32, Vec<&'a str>)> {
    let mut phase = None;
    let mut rest = Vec::new();
    let mut depth = 0usize;
    let mut pos = 0;
    while pos < tokens.len() {
        if depth == 1
            && let ["(", "phase", number, ")", ..] = &tokens[pos..]
        {
            if phase.is_some() {
                return Err("duplicate phase".into());
            }
            phase = Some(number.parse::<u32>()?);
            pos += 4;
            continue;
        }
        let word = tokens[pos];
        if word == "(" {
            depth += 1;
        } else if word == ")" {
            depth = depth.checked_sub(1).ok_or("unexpected delimiter")?;
        }
        rest.push(word);
        pos += 1;
    }
    Ok((phase.unwrap_or(0), rest))
}

// Insert the guard after the full signature and locals. A folded first
// instruction must stay intact, including any nested argument expressions.
fn body_start(words: &[&str]) -> Res<usize> {
    let mut pos = 3;
    while matches!(
        &words[pos..],
        ["(", "export" | "type" | "param" | "result" | "local", ..]
    ) {
        let mut depth = 0usize;
        loop {
            match *words.get(pos).ok_or("unterminated function declaration")? {
                "(" => depth += 1,
                ")" => depth -= 1,
                _ => {}
            }
            pos += 1;
            if depth == 0 {
                break;
            }
        }
    }
    Ok(pos)
}

// JIT bindings must see the source module's indices and access rules,
// never private helper globals or the mutable storage for frozen roots.
pub(super) struct Environment {
    pub functions: usize,
    pub globals: Vec<Option<(u32, bool)>>,
    pub clock: String,
}
pub(super) fn lower(text: &str) -> Res<(String, Environment)> {
    let mut prefix = "$__phase".to_owned();
    while text.contains(&prefix) {
        prefix.push('_');
    }
    let fields = super::type_link::fields(text)?;
    // Function indices in element abbreviations and ref.func expressions
    // belong to the original module. Never let a new start or accessor
    // satisfy an otherwise invalid index.
    let func_count = fields
        .iter()
        .filter(|f| {
            matches!(
                f.tokens.as_slice(),
                ["(", "func", ..] | ["(", "import", _, _, "(", "func", ..]
            )
        })
        .count();
    for field in &fields {
        let mut depth = 0;
        let mut elem = None;
        let mut prev = "";
        for &word in &field.tokens {
            if word == "(" {
                depth += 1;
            }
            if word == "elem" {
                elem = Some(depth);
            }
            if (prev == "ref.func" || elem == Some(depth))
                && word.starts_with(|ch: char| ch.is_ascii_digit())
            {
                let n = word.replace('_', "");
                let index = match n.strip_prefix("0x") {
                    Some(s) => usize::from_str_radix(s, 16)?,
                    None => n.parse::<usize>()?,
                };
                if index >= func_count {
                    return Err("element references unknown function".into());
                }
            }
            if word == ")" {
                if elem == Some(depth) {
                    elem = None;
                }
                depth -= 1;
            }
            prev = word;
        }
    }
    let indirect = fields.iter().any(|field| {
        field.tokens.iter().any(|word| {
            matches!(
                *word,
                "func.new"
                    | "call_ref"
                    | "return_call_ref"
                    | "call_indirect"
                    | "return_call_indirect"
                    | "resume"
                    | "resume_throw"
                    | "switch"
            )
        })
    });
    let mut ordinary = BTreeSet::new();
    let mut exports = Vec::new();
    let mut funcs = BTreeMap::new();
    let mut starts = BTreeMap::new();
    let mut sources = BTreeMap::new();
    let mut frozen = BTreeMap::new();
    let mut retired = BTreeSet::new();
    let mut bodies = Vec::new();
    let mut out = String::from("(module ");
    let mut helpers = String::new();
    let mut promotions = BTreeMap::<u32, Vec<_>>::new();
    let mut locals = String::new();
    let mut transitions = BTreeMap::<u32, String>::new();
    for field in &fields {
        let (phase, tokens) = split(&field.tokens)?;
        if !matches!(tokens.get(1), Some(&"start" | &"func" | &"global"))
            && tokens.len() != field.tokens.len()
        {
            return Err("unexpected phase annotation".into());
        }
        match tokens.as_slice() {
            ["(", "start", id, ")"] => {
                if starts.insert(phase, *id).is_some() {
                    return Err("duplicate start phase".into());
                }
            }
            ["(", "func", id, ..] if id.starts_with('$') => {
                if tokens.contains(&"import") {
                    return Err("imported function in phased module".into());
                }
                funcs.insert(*id, phase);
                if indirect && phase > 0 {
                    transitions.entry(phase).or_default();
                }
                bodies.push((phase, tokens));
            }
            ["(", "import", _, _, "(", "func", id, ..] if id.starts_with('$') => {
                funcs.insert(*id, 0);
                out.push_str(&tokens.join(" "));
            }
            ["(", "import", _, _, "(", "global", id, ..] if id.starts_with('$') => {
                ordinary.insert(*id);
                out.push_str(&tokens.join(" "));
            }
            ["(", "export", _, "(", kind, id, ")", ")"] if id.starts_with('$') => {
                exports.push((*kind, *id, tokens.join(" ")));
            }
            ["(", "global", id, ..]
                if phase == 0
                    && !tokens.contains(&"freezable")
                    && !tokens.contains(&"freeze")
                    && id.starts_with('$') =>
            {
                if tokens.contains(&"global.get") || tokens.contains(&"ref.func") {
                    return Err("invalid phase global initializer".into());
                }
                ordinary.insert(*id);
                out.push_str(&tokens.join(" "));
            }
            ["(", "global", id, "(", "mut", rest @ .., ")"] => {
                let ["(", "ref", "null", ty, ")", ")", "freezable", init @ ..] = rest else {
                    return Err("expected a freezable global".into());
                };
                if init.contains(&"global.get") || init.contains(&"ref.func") {
                    return Err("invalid reference in freezable initializer".into());
                }
                let n = sources.len();
                let end = phase.checked_add(1).ok_or("phase overflow")?;
                sources.insert(*id, (*ty, n, phase));
                let step = transitions.entry(end).or_default();
                write!(step, "i32.const 1 global.set {prefix}_done{n} ")?;
                let init = init.join(" ");
                write!(out, "(global {id} (mut (ref null {ty})) {init})")?;
            }
            ["(", "global", id, rest @ .., ")"] if phase > 0 => {
                let ["(", "ref", ty, ")", "(", "freeze", source, ")"] = rest else {
                    return Err("expected a frozen global".into());
                };
                let (src, _, owner) = sources.get(source).ok_or("unknown source global")?;
                if *owner != phase - 1 {
                    return Err("freeze must follow the owning phase".into());
                }
                if !retired.insert(*source) {
                    return Err("source global is already frozen".into());
                }
                let n = frozen.len();
                frozen.insert(*id, (phase, n, *ty));
                write!(out, "(global {id} (mut (ref null {ty})) (ref.null {ty}))")?;
                write!(
                    helpers,
                    "(func {prefix}_read{n} (result (ref {ty})) global.get {id} ref.as_non_null)"
                )?;
                if src == ty {
                    let step = transitions.entry(phase).or_default();
                    write!(step, "global.get {source} ref.as_non_null global.set {id} ")?;
                } else {
                    promotions
                        .entry(phase)
                        .or_default()
                        .push((*source, *src, *id, *ty));
                }
            }
            [
                "(",
                "type" | "rec" | "memory" | "data" | "table" | "elem" | "tag" | "env",
                ..,
            ] if phase == 0 => {
                if tokens.contains(&"global.get") {
                    return Err("phase globals are unavailable in initializers".into());
                }
                out.push_str(&tokens.join(" "));
            }
            _ => return Err("unsupported declaration in phased module".into()),
        }
    }
    // Roots can share a child or even alias one another. Freeze them in
    // one graph walk to avoid retiring an alias before its own transition.
    for (phase, roots) in promotions {
        let step = transitions.entry(phase).or_default();
        if let [(source, src, id, ty)] = roots.as_slice() {
            write!(
                step,
                "global.get {source} ref.freeze {ty} {src} global.set {id} "
            )?;
            continue;
        }
        let tmp = format!("{prefix}_roots{phase}");
        let old = format!("{tmp}_src");
        let new = format!("{tmp}_dst");
        write!(out, "(type {old} freezable (struct ")?;
        for (source, src, _, _) in &roots {
            write!(out, "(field (ref null {src}))")?;
            write!(step, "global.get {source} ")?;
        }
        write!(out, "))(type {new} (freeze {old}) (struct ")?;
        write!(locals, "(local {tmp} (ref null {new})) ")?;
        write!(
            step,
            "struct.new {old} ref.freeze {new} {old} local.set {tmp} "
        )?;
        for (i, (_, _, id, ty)) in roots.iter().enumerate() {
            write!(out, "(field (ref {ty}))")?;
            write!(
                step,
                "local.get {tmp} struct.get {new} {i} global.set {id} "
            )?;
        }
        out.push_str("))");
        write!(step, "ref.null {new} local.set {tmp} ")?;
    }
    for (kind, id, export) in exports {
        if kind == "global" && sources.contains_key(id) {
            return Err("freezable globals cannot be exported".into());
        }
        out.push_str(&export);
    }
    if indirect {
        write!(out, "(global {prefix}_current (mut i32) (i32.const 0))")?;
    }
    for (id, (ty, index, _)) in &sources {
        let done = format!("{prefix}_done{index}");
        write!(out, "(global {done} (mut i32) (i32.const 0))")?;
        let guard = format!("global.get {done} if unreachable end");
        write!(
            helpers,
            "(func {prefix}_get{index} (result (ref null {ty})) {guard} global.get {id})
             (func {prefix}_set{index} (param (ref null {ty})) {guard} local.get 0 global.set {id})"
        )?;
    }
    let mut atomic_access = 0;
    for (phase, tokens) in bodies {
        let first = if indirect && phase > 0 {
            let pos = body_start(&tokens)?;
            write!(
                out,
                "{} global.get {prefix}_current i32.const {phase} i32.lt_u if unreachable end ",
                tokens[..pos].join(" ")
            )?;
            pos
        } else {
            0
        };
        let mut words = tokens.into_iter().skip(first);
        while let Some(word) = words.next() {
            match word {
                "global.get" | "global.set" => {
                    let id = words.next().ok_or("missing global")?;
                    let op = if word == "global.set" { "set" } else { "get" };
                    if ordinary.contains(id) {
                        write!(out, "{word} {id} ")?;
                    } else if let Some((_, n, owner)) = sources.get(id) {
                        if *owner > phase {
                            return Err("forward global reference".into());
                        }
                        write!(out, "call {prefix}_{op}{n} ")?;
                    } else {
                        let &(available, n, _) = frozen.get(id).ok_or("unknown phase global")?;
                        if available > phase || op == "set" {
                            return Err("invalid access to frozen global".into());
                        }
                        write!(out, "call {prefix}_read{n} ")?;
                    }
                }
                opname if opname.starts_with("global.atomic.") => {
                    let order = words.next().ok_or("missing atomic ordering")?;
                    let id = words.next().ok_or("missing atomic global")?;
                    if ordinary.contains(id) {
                        write!(out, "{opname} {order} {id} ")?;
                        continue;
                    }
                    // A typed helper preserves folded syntax and leaves
                    // the actual atomic instruction under the entity lock.
                    let label = format!("{prefix}_atomic{atomic_access}");
                    atomic_access += 1;
                    write!(out, "call {label} ")?;
                    if let Some((ty, n, owner)) = sources.get(id) {
                        if *owner > phase {
                            return Err("forward atomic global reference".into());
                        }
                        let count = match opname {
                            "global.atomic.get" => 0,
                            "global.atomic.set" | "global.atomic.rmw.xchg" => 1,
                            "global.atomic.rmw.cmpxchg" => 2,
                            _ => {
                                return Err(
                                    "invalid atomic operation on a freezable reference".into()
                                );
                            }
                        };
                        write!(helpers, "(func {label} ")?;
                        for _ in 0..count {
                            write!(helpers, "(param (ref null {ty})) ")?;
                        }
                        if opname != "global.atomic.set" {
                            write!(helpers, "(result (ref null {ty})) ")?;
                        }
                        write!(helpers, "global.get {prefix}_done{n} if unreachable end ")?;
                        for i in 0..count {
                            write!(helpers, "local.get {i} ")?;
                        }
                        write!(helpers, "{opname} {order} {id})")?;
                    } else {
                        let &(available, _, ty) = frozen.get(id).ok_or("unknown atomic global")?;
                        if available > phase || opname != "global.atomic.get" {
                            return Err("invalid atomic access to frozen global".into());
                        }
                        write!(
                            helpers,
                            "(func {label} (result (ref {ty})) {opname} {order} {id} ref.as_non_null)"
                        )?;
                    }
                }
                "call" | "return_call" | "ref.func" => {
                    let id = words.next().ok_or("missing function")?;
                    if *funcs.get(id).ok_or("unknown phase function")? > phase {
                        return Err("forward phase reference".into());
                    }
                    write!(out, "{word} {id} ")?;
                }
                _ => write!(out, "{word} ")?,
            }
        }
    }
    out.push_str(&helpers);
    write!(out, "(func {prefix}_start {locals}")?;
    let mut phases = transitions.keys().chain(starts.keys()).collect::<Vec<_>>();
    phases.sort_unstable();
    phases.dedup();
    for phase in phases {
        if let Some(code) = transitions.get(phase) {
            out.push_str(code);
        }
        if indirect && *phase > 0 {
            write!(out, "i32.const {phase} global.set {prefix}_current ")?;
        }
        if let Some(start) = starts.get(phase) {
            if funcs.get(start) != Some(phase) {
                return Err("start phase mismatch".into());
            }
            // Each start must consume and produce exactly zero values.
            write!(out, "block call {start} end ")?;
        }
    }
    write!(out, ")(start {prefix}_start))")?;
    let globals = fields
        .iter()
        .filter_map(|f| match f.tokens.as_slice() {
            ["(", "global", name, ..] | ["(", "import", _, _, "(", "global", name, ..] => {
                Some(*name)
            }
            _ => None,
        })
        .map(|name| {
            sources
                .get(name)
                .map(|(_, _, p)| (*p, false))
                .or_else(|| frozen.get(name).map(|(p, _, _)| (*p, true)))
        })
        .collect();
    Ok((
        out,
        Environment {
            functions: func_count,
            globals,
            clock: format!("{prefix}_current"),
        },
    ))
}
