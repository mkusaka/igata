//! Text-only frozen value experiment. Build precise edge maps from typed
//! fields. Never infer graph edges from integer or floating-point bit patterns.
use super::*;
use std::string::String;
use wast::lexer::{Lexer, TokenKind::*};
fn idx(t: ValType) -> Res<usize> {
    if let ValType::Ref(r) = t
        && let HeapType::Concrete(i) | HeapType::Exact(i) = r.heap_type()
        && let Some(j) = i.as_module_index()
    {
        return Ok(j as usize);
    }
    Err("expected concrete graph type".into())
}
pub(super) fn rules(m: &Module, a: usize, b: usize) -> Res<String> {
    let mut pairs = std::collections::BTreeMap::new();
    let mut queue = vec![(a, b)];
    let mut text = String::from("&[");
    while let Some((s, d)) = queue.pop() {
        let key = m.canonical(s as u32);
        let value = m.canonical(d as u32);
        if let Some(prev) = pairs.insert(key, value) {
            if prev != value {
                return Err("ambiguous frozen type".into());
            }
            continue;
        }
        let src = &m.fields[s];
        let dst = &m.fields[d];
        let array = m.arrays.contains_key(&s);
        if !m.object[s]
            || !m.object[d]
            || src.len() != dst.len()
            || m.shared_types[s] != m.shared_types[a]
            || m.shared_types[d] != m.shared_types[a]
            || array != m.arrays.contains_key(&d)
        {
            return Err("incompatible frozen layout".into());
        }
        write!(text, "({key},{value},{array},&[")?;
        match (m.descriptors[s], m.descriptors[d]) {
            (Some(from), Some(to)) => {
                queue.push((from as usize, to as usize));
                write!(text, "(usize::MAX,false,{}),", m.canonical(from))?;
            }
            (None, None) => {}
            _ => return Err("incompatible frozen descriptor".into()),
        }
        for (i, (from, to)) in src.iter().zip(dst).enumerate() {
            if to.ty.mutable {
                return Err("mutable frozen destination".into());
            }
            match (from.ty.element_type, to.ty.element_type) {
                (StorageType::Val(x @ ValType::Ref(_)), StorageType::Val(y @ ValType::Ref(r))) => {
                    let ValType::Ref(input) = x else {
                        unreachable!()
                    };
                    // Values outside the object heap do not carry generations.
                    // A nullable-to-required conversion still needs a null check.
                    if input.heap_type() == r.heap_type()
                        && match r.heap_type() {
                            HeapType::Abstract { ty, .. } => matches!(
                                ty,
                                AbstractHeapType::I31
                                    | AbstractHeapType::Func
                                    | AbstractHeapType::NoFunc
                                    | AbstractHeapType::Extern
                                    | AbstractHeapType::NoExtern
                                    | AbstractHeapType::None
                            ),
                            HeapType::Concrete(_) | HeapType::Exact(_) => !m.object[idx(x)?],
                        }
                    {
                        if input.is_nullable() && !r.is_nullable() {
                            write!(text, "({i},false,u32::MAX),")?;
                        }
                        continue;
                    }
                    if matches!(r.heap_type(), HeapType::Exact(_))
                        && !matches!(input.heap_type(), HeapType::Exact(_))
                    {
                        return Err("freeze cannot make an inexact edge exact".into());
                    }
                    let edge = idx(x)?;
                    queue.push((edge, idx(y)?));
                    write!(
                        text,
                        "({i},{},{}),",
                        r.is_nullable(),
                        m.canonical(edge as u32)
                    )?;
                }
                (x, y) if x == y => {}
                _ => return Err("incompatible frozen fields".into()),
            }
        }
        text.push_str("]),")
    }
    text.push(']');
    Ok(text)
}
pub fn encode(text: &str, globals: &mut string_text::Globals) -> Res<(Vec<u8>, constructors::Map)> {
    if !text.contains("ref.freeze") {
        return super::flex::encode(text, globals);
    }
    let mut tokens = Vec::new();
    for t in Lexer::new(text).iter(0) {
        let t = t?;
        if !matches!(t.kind, Whitespace | LineComment | BlockComment) {
            tokens.push(t)
        }
    }
    let mut free = std::collections::BTreeSet::new();
    let mut pairs = std::collections::BTreeMap::new();
    let mut funcs = Vec::new();
    let mut out = String::new();
    let mut prefix = "$__igata_freeze".to_owned();
    while text.contains(&prefix) {
        prefix.push('_')
    }
    let mut i = 0;
    while i + 1 < tokens.len() {
        let word = |j: usize| tokens.get(j).map(|t| t.src(text)).unwrap_or("");
        let name = |j: usize| -> Res<&str> {
            if tokens.get(j).is_some_and(|t| t.kind == Id) {
                Ok(word(j))
            } else {
                Err("expected named freezable type".into())
            }
        };
        match word(i) {
            "freezable" if i >= 2 && word(i - 2) == "type" => {
                free.insert(name(i - 1)?);
            }
            "(" if word(i + 1) == "freeze"
                && i >= 2
                && word(i - 2) == "type"
                && word(i + 3) == ")" =>
            {
                pairs.insert(name(i - 1)?, name(i + 2)?);
                i += 3;
            }
            "ref.freeze" => {
                let dst = name(i + 1)?;
                let src = name(i + 2)?;
                if !free.contains(src) || pairs.get(dst) != Some(&src) {
                    return Err("undeclared freeze pair".into());
                }
                write!(out, "call {prefix}{} ", funcs.len())?;
                funcs.push((src, dst));
                i += 2;
            }
            t => {
                out.push_str(t);
                out.push(' ');
            }
        }
        i += 1;
    }
    if tokens.last().is_none_or(|t| t.kind != RParen) {
        return Err("expected module".into());
    }
    for (i, (src, dst)) in funcs.iter().enumerate() {
        write!(
            out,
            "(func {prefix}{i} (param (ref null {src})) (result (ref {dst})) unreachable)"
        )?;
    }
    out.push(')');
    let (bytes, mut map) = super::flex::encode(&out, globals)?;
    let mut copy = bytes.clone();
    super::half_lower::decode(&mut copy)?;
    let (m, bodies) = parse(&copy)?;
    for (f, _) in bodies.iter().rev().skip(map.len()).take(funcs.len()) {
        let sig = m.sig(f.index);
        let src = idx(sig.params()[0])?;
        let dst = idx(sig.results()[0])?;
        rules(&m, src, dst)?;
        map.insert(
            f.index,
            constructors::Constructor::freeze(m.shared_types[src], src, dst),
        );
    }
    Ok((bytes, map))
}
