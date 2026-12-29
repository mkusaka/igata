//! Ordered initialization for the frozen-values text experiment.
//! Turn phase boundaries into calls in one private core start function.
//! Only direct calls are allowed so the phase order is statically checkable.
use super::Res;
use std::collections::BTreeMap;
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

pub fn lower(text: &str) -> Res<String> {
    let mut prefix = "$__phase".to_owned();
    while text.contains(&prefix) {
        prefix.push('_');
    }
    let fields = super::type_link::fields(text)?;
    let mut funcs = BTreeMap::new();
    let mut starts = BTreeMap::new();
    let mut sources = BTreeMap::new();
    let mut frozen = BTreeMap::new();
    let mut bodies = Vec::new();
    let mut out = String::from("(module ");
    let mut helpers = String::new();
    let mut transitions = BTreeMap::<u32, String>::new();
    for field in &fields {
        let (phase, tokens) = split(&field.tokens)?;
        match tokens.as_slice() {
            ["(", "start", id, ")"] => {
                if starts.insert(phase, *id).is_some() {
                    return Err("duplicate start phase".into());
                }
            }
            ["(", "func", id, ..] if id.starts_with('$') => {
                funcs.insert(*id, phase);
                bodies.push((phase, tokens));
            }
            ["(", "global", id, "(", "mut", rest @ .., ")"] if phase == 0 => {
                let ["(", "ref", "null", ty, ")", ")", "freezable", init @ ..] = rest else {
                    return Err("expected a freezable global".into());
                };
                if init.contains(&"global.get") {
                    return Err("invalid reference in freezable initializer".into());
                }
                let n = sources.len();
                sources.insert(*id, (*ty, n));
                let init = init.join(" ");
                write!(out, "(global {id} (mut (ref null {ty})) {init})")?;
            }
            ["(", "global", id, rest @ .., ")"] if phase > 0 => {
                let ["(", "ref", ty, ")", "(", "freeze", source, ")"] = rest else {
                    return Err("expected a frozen global".into());
                };
                let (src, index) = sources.get(source).ok_or("unknown source global")?;
                let n = frozen.len();
                frozen.insert(*id, (phase, n));
                write!(out, "(global {id} (mut (ref null {ty})) (ref.null {ty}))")?;
                write!(
                    helpers,
                    "(func {prefix}_read{n} (result (ref {ty})) global.get {id} ref.as_non_null)"
                )?;
                let step = transitions.entry(phase).or_default();
                write!(step, "global.get {source} ")?;
                if src == ty {
                    step.push_str("ref.as_non_null ");
                } else {
                    write!(step, "ref.freeze {ty} {src} ")?;
                }
                let flag = format!("{prefix}_done{index}");
                write!(step, "global.set {id} i32.const 1 global.set {flag} ")?;
            }
            ["(", "type" | "memory" | "data", ..] if phase == 0 => {
                if tokens.contains(&"global.get") {
                    return Err("phase globals are unavailable in initializers".into());
                }
                out.push_str(&tokens.join(" "));
            }
            _ => return Err("unsupported declaration in phased module".into()),
        }
    }
    for (id, (ty, index)) in &sources {
        let done = format!("{prefix}_done{index}");
        write!(out, "(global {done} (mut i32) (i32.const 0))")?;
        let guard = format!("global.get {done} if unreachable end");
        write!(
            helpers,
            "(func {prefix}_get{index} (result (ref null {ty})) {guard} global.get {id})
             (func {prefix}_set{index} (param (ref null {ty})) {guard} local.get 0 global.set {id})"
        )?;
    }
    for (phase, tokens) in bodies {
        let mut words = tokens.into_iter();
        while let Some(word) = words.next() {
            match word {
                "global.get" | "global.set" => {
                    let id = words.next().ok_or("missing global")?;
                    let op = if word == "global.set" { "set" } else { "get" };
                    if let Some((_, n)) = sources.get(id) {
                        write!(out, "call {prefix}_{op}{n} ")?;
                    } else {
                        let &(available, n) = frozen.get(id).ok_or("unknown phase global")?;
                        if available > phase || op == "set" {
                            return Err("invalid access to frozen global".into());
                        }
                        write!(out, "call {prefix}_read{n} ")?;
                    }
                }
                "call" | "return_call" | "ref.func" => {
                    let id = words.next().ok_or("missing function")?;
                    if *funcs.get(id).ok_or("unknown phase function")? > phase {
                        return Err("forward phase reference".into());
                    }
                    write!(out, "{word} {id} ")?;
                }
                "call_ref" | "return_call_ref" | "call_indirect" | "return_call_indirect" => {
                    return Err("indirect call in phased module".into());
                }
                _ => write!(out, "{word} ")?,
            }
        }
    }
    out.push_str(&helpers);
    write!(out, "(func {prefix}_start ")?;
    let mut phases = transitions.keys().chain(starts.keys()).collect::<Vec<_>>();
    phases.sort_unstable();
    phases.dedup();
    for phase in phases {
        if let Some(code) = transitions.get(phase) {
            out.push_str(code);
        }
        if let Some(start) = starts.get(phase) {
            if funcs.get(start) != Some(phase) {
                return Err("start phase mismatch".into());
            }
            write!(out, "call {start} ")?;
        }
    }
    write!(out, ")(start {prefix}_start))")?;
    Ok(out)
}
