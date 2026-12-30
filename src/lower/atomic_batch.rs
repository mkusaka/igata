//! Post-tested loops with one shared atomic operation per iteration.
//! Keep every atomic event. Only the invariant bounds check, lock and
//! guest loop bookkeeping can be amortized across this bounded batch.
use super::*;
use crate::fold::Instruction;

pub(super) fn header(
    m: &Module,
    body: &[Instruction<'_>],
    counter: u32,
    condition: usize,
    raw: &[u8],
    start: usize,
) -> Option<String> {
    if !matches!(body.len(), 4 | 5) {
        return None;
    }
    let args = body.len() - 2;
    let pos = body[args].1;
    if raw[pos] != 0xfe {
        return None;
    }
    let mut reader = BinaryReader::new(&raw[pos + 1..], 0);
    let op = reader.read_var_u32().ok()?;
    if !matches!((op, args), (0x1e..=0x47, 2) | (0x48..=0x4e, 3)) {
        return None;
    }
    let (index, offset) = atomic_memarg(&mut reader).ok()?;
    if !m.memories.get(index as usize)?.shared {
        return None;
    }
    let output = match body[args + 1].0 {
        Drop => None,
        LocalSet { local_index } if local_index != counter => Some(local_index),
        _ => return None,
    };
    let value = |i: usize| match body[i].0 {
        I32Const { value } => Some((value as u32).to_string()),
        I64Const { value } => Some((value as u64).to_string()),
        LocalGet { local_index } if local_index != counter && Some(local_index) != output => {
            Some(format!("x[{local_index}]"))
        }
        _ => None,
    };
    let addr = value(0)?;
    let arg = value(1)?;
    let replacement = if args == 3 { value(2)? } else { "0".into() };
    let mem = memory(index);
    let store = output.map_or_else(|| "let _=".into(), |i| format!("x[{i}]="));
    let trace = if m.capi_trace {
        format!("rt.trace_pc={};", start + args)
    } else {
        String::new()
    };
    // The block entry tick already paid for one iteration. The first
    // access can trap, so debit the remaining iterations only on success.
    let cost = body.len() + 5;
    Some(format!(
        "let extra=((x[{counter}] as u32).wrapping_sub(1) as u64).min(rt.limits.fuel/{cost}).min(63);
        if extra>=3 {{
            {trace}
            {store}{mem}.atomic_repeat({op},{addr},{offset},{arg},{replacement},extra as u32+1)?;
            rt.limits.fuel-=extra*{cost};
            x[{counter}]=(x[{counter}] as u32).wrapping_sub(extra as u32+1) as u64;
            x[{condition}]=x[{counter}];
        }} else {{"
    ))
}
