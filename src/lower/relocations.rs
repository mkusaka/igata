//! Compact runs of position-independent i32 stores in long initializers.
//! Keep the existing fragment boundaries, fuel checks and store order.
use super::*;
use crate::fold::Instruction;
use wasmparser::MemArgTarget;

// Nonnegative selectors read globals, negative selectors encode locals.
fn source(m: &Module, ops: &[Instruction<'_>]) -> Option<(usize, i64, u32)> {
    match ops {
        [
            (GlobalGet { global_index }, ..),
            (I32Const { value }, ..),
            (I32Add, ..),
            ..,
        ] if !m.bound_global(*global_index as usize) => {
            Some((3, i64::from(*global_index), *value as u32))
        }
        [(LocalGet { local_index }, ..), ..] => Some((1, !i64::from(*local_index), 0)),
        _ => None,
    }
}

struct Store {
    len: usize,
    base: i64,
    dst: u32,
    src: i64,
    add: u32,
    tee: u64,
}

fn store(m: &Module, ops: &[Instruction<'_>]) -> Option<Store> {
    let (a, base, dst) = source(m, ops)?;
    let (b, src, add) = source(m, &ops[a..])?;
    let mut len = a + b;
    let mut tee = 0;
    if let LocalTee { local_index } = ops.get(len)?.0 {
        tee = u64::from(local_index) + 1;
        len += 1;
    }
    let I32Store { memarg } = &ops.get(len)?.0 else {
        return None;
    };
    if !matches!(memarg.target, MemArgTarget::Memory(0))
        || memarg.offset != 0
        || memarg.ordering.is_some()
        || ops[..=len].iter().any(|op| op.3)
    {
        return None;
    }
    Some(Store {
        len: len + 1,
        base,
        dst,
        src,
        add,
        tee,
    })
}

fn globals(m: &Module, ops: &[Instruction<'_>]) -> Res<Option<(usize, String)>> {
    let mut entries = Vec::new();
    let mut len = 0;
    while let [
        (GlobalGet { global_index: src }, ..),
        (I32Const { value }, ..),
        (I32Add, ..),
        (GlobalSet { global_index: dst }, ..),
        ..,
    ] = &ops[len..]
    {
        if m.bound_global(*src as usize)
            || m.bound_global(*dst as usize)
            || ops[len..len + 4].iter().any(|op| op.3)
        {
            break;
        }
        entries.push((*src, *value as u32, *dst));
        len += 4;
    }
    if entries.len() < 4 {
        return Ok(None);
    }
    let mut code = String::from("for &(src,add,dst) in &[");
    for (src, add, dst) in entries {
        write!(code, "({src}usize,{add}u32,{dst}usize),")?;
    }
    code.push_str("]{rt.globals[dst]=(rt.globals[src] as u32).wrapping_add(add) as u64;if WIDE{rt.high_globals[dst]=0;}}");
    Ok(Some((len, code)))
}

pub(super) fn plan(
    m: &Module,
    ops: &[Instruction<'_>],
    fragment: usize,
) -> Res<std::collections::BTreeMap<usize, (usize, String)>> {
    let mut runs = std::collections::BTreeMap::new();
    // Shared global access must go through the entity synchronization guard.
    if m.capi_trace || m.entities() || !m.half.is_empty() {
        return Ok(runs);
    }
    let private = m.memories.first().is_some_and(|mem| !mem.shared);
    for (part, chunk) in ops.chunks(fragment).enumerate() {
        let mut i = 0;
        while i < chunk.len() {
            let start = i;
            if let Some((len, code)) = globals(m, &chunk[i..])? {
                runs.insert(part * fragment + i, (len, code));
                i += len;
                continue;
            }
            let mut entries = Vec::new();
            if private {
                while let Some(entry) = store(m, &chunk[i..]) {
                    i += entry.len;
                    entries.push(entry);
                }
            }
            if entries.len() < 4 {
                i = i.max(start + 1);
                continue;
            }
            let mut code = String::from("for &(base,dst,src,add,tee) in &[");
            for Store {
                base,
                dst,
                src,
                add,
                tee,
                ..
            } in entries
            {
                write!(code, "({base}i64,{dst}u32,{src}i64,{add}u32,{tee}usize),")?;
            }
            code.push_str(
                "]{let addr=if base<0{x[(!base) as usize]}else{(rt.globals[base as usize] as u32).wrapping_add(dst) as u64};\
                let v=if src<0{x[(!src) as usize]}else{(rt.globals[src as usize] as u32).wrapping_add(add) as u64};\
                if tee!=0{x[tee-1]=v;}\
                Runtime::store_to(&mut rt.memory,54,addr,0,v)?;}",
            );
            runs.insert(part * fragment + start, (i - start, code));
        }
    }
    Ok(runs)
}
