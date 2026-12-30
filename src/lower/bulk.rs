//! Checked contiguous memory loops. Generate a guarded fast path alongside
//! the ordinary scalar block, preserving per-access trap order on failure.
use crate::{Module, fold::Instruction};
use wasmparser::{
    MemArg, MemArgTarget,
    Operator::{self, *},
};

fn advance(ops: &[Instruction<'_>], index: u32, width: u32) -> bool {
    matches!(ops, [
        (LocalGet { local_index: from }, ..), (literal, ..),
        (add, ..), (LocalSet { local_index: to }, ..)
    ] if *from == index && *to == index && match (literal,add) {
        // Validation ties the local type to the memory's address type.
        (I32Const { value }, I32Add) => *value == width as i32,
        (I64Const { value }, I64Add) => *value == width as i64,
        _ => false,
    })
}

fn access(arg: &MemArg) -> Option<(u32, u64, usize)> {
    let MemArgTarget::Memory(index) = arg.target else {
        return None;
    };
    if arg.ordering.is_some() {
        return None;
    }
    Some((1 << arg.max_align, arg.offset, index as usize))
}

fn load(op: &Operator<'_>) -> Option<(u32, u64, usize)> {
    match op {
        I32Load { memarg }
        | I64Load { memarg }
        | I32Load8U { memarg }
        | I32Load8S { memarg }
        | I32Load16U { memarg }
        | I32Load16S { memarg }
        | I64Load8U { memarg }
        | I64Load8S { memarg }
        | I64Load16U { memarg }
        | I64Load16S { memarg }
        | I64Load32U { memarg }
        | I64Load32S { memarg }
        | F32Load { memarg }
        | F64Load { memarg } => access(memarg),
        _ => None,
    }
}

fn store(op: &Operator<'_>) -> Option<(u32, u64, usize)> {
    match op {
        I32Store { memarg }
        | I64Store { memarg }
        | I32Store8 { memarg }
        | I32Store16 { memarg }
        | I64Store8 { memarg }
        | I64Store16 { memarg }
        | I64Store32 { memarg }
        | F32Store { memarg }
        | F64Store { memarg } => access(memarg),
        _ => None,
    }
}

pub(super) fn header(
    m: &Module,
    body: &[Instruction<'_>],
    counter: u32,
    condition: usize,
) -> Option<String> {
    // Binary16 loads and stores carry f32 placeholders through validation.
    // Their physical width and conversion semantics differ.
    if !matches!(body.len(), 7 | 9 | 12)
        || (!m.half.is_empty() && body.iter().any(|op| m.half.contains_key(&op.1)))
    {
        return None;
    }
    let LocalGet { local_index: dst } = body[0].0 else {
        return None;
    };
    if dst == counter {
        return None;
    }
    // Effective offsets saturate on overflow. The span guard proves
    // both endpoints fit a host slice index before either one is cast.
    // Only memory32 caps a host-extended buffer at its address space.
    let (width, offset, index) = if body.len() == 7 {
        store(&body[2].0)?
    } else {
        load(&body[2].0)?
    };
    let memory = m.memories.get(index)?;
    if memory.shared {
        return None;
    }
    let buffer = if index == 0 {
        "rt.memory".to_string()
    } else {
        format!("rt.extra[{}].memory", index - 1)
    };
    let length_of = |idx: usize, wide: bool| {
        let raw = if idx == 0 {
            "rt.memory.len() as u64".to_string()
        } else {
            format!("rt.memory_at({idx}).map_or(0,|b|b.len() as u64)")
        };
        if wide {
            raw
        } else {
            format!("({raw}).min(1<<32)")
        }
    };
    let length = length_of(index, memory.memory64);
    let bump = |index, wide| {
        let kind = if wide { "u64" } else { "u32" };
        format!("x[{index}]=(x[{index}] as {kind}).wrapping_add(bytes as {kind}) as u64;")
    };
    let cost = body.len() + 5;
    let (width, setup, span, action) = match body.len() {
        7 => {
            let advance_dst = bump(dst, memory.memory64);
            if !advance(&body[3..], dst, width) {
                return None;
            }
            let (value, splat) = match body[1].0 {
                LocalGet { local_index: i } if i != counter && i != dst => {
                    (format!("x[{i}]"), width == 1)
                }
                I32Const { value } => pattern(value as u32 as u64, width),
                I64Const { value } => pattern(value as u64, width),
                F32Const { value } => pattern(value.bits() as u64, width),
                F64Const { value } => pattern(value.bits(), width),
                _ => return None,
            };
            let emit = |span: &str| {
                if splat {
                    format!("{buffer}[{span}].fill(byte as u8);")
                } else {
                    format!(
                        "for word in {buffer}[{span}].chunks_exact_mut({width}) {{
                            word.copy_from_slice(&byte.to_le_bytes()[..{width}]);
                        }}"
                    )
                }
            };
            let single_fill = emit("d as usize..end");
            let chunk_fill = emit(&format!("at..at+{}", 64 * width));
            // Bound the full writable prefix once. Long fills can issue a
            // single slice operation only if interruption is impossible.
            // Otherwise keep fixed-size chunks and poll every 64 elements.
            // The block entry already consumed the first iteration's fuel.
            let chunk = 64 * width;
            debug_assert!(cost * 64 <= 1024);
            return Some(format!(
                "let d=x[{dst}].saturating_add({offset});
                let len={length};
                let funded=((x[{counter}] as u32).wrapping_sub(1) as u64).min(rt.limits.fuel/{cost})+1;
                let writable=len.saturating_sub(d)/{width};
                let ready=funded.min(writable);
                if ready>1 {{
                    let single=ready<64 || (ready>=128 && rt.can_batch_without_poll());
                    let trips=if single{{ready}}else{{ready&!63}};
                    let bytes=trips*{width};
                    let byte={value};
                    let end=(d+bytes) as usize;
                    if single {{
                        rt.limits.fuel-=(trips-1)*{cost};
                        {single_fill}
                    }} else {{
                        rt.limits.fuel-=63*{cost};
                        let mut at=d as usize;
                        loop {{
                            {chunk_fill}
                            at+={chunk};
                            if at==end {{break}}
                            rt.tick(64*{cost})?;
                        }}
                    }}
                    {advance_dst}
                    x[{counter}]=(x[{counter}] as u32).wrapping_sub(trips as u32) as u64;
                    x[{condition}]=x[{counter}];
                }} else {{"
            ));
        }
        9 => {
            let LocalGet { local_index: src } = body[1].0 else {
                return None;
            };

            if src == counter
                || src == dst
                || !matches!(body[4].0, LocalSet{local_index:i} if i==dst)
                || !advance(&body[5..], src, width)
            {
                return None;
            }
            // Validation ensures the reduction and load agree on the
            // accumulator type. Extend before arithmetic, including for
            // narrower negative operands in a 64-bit recurrence.
            let kind = match body[2].0 {
                I32Load8U { .. }
                | I32Load8S { .. }
                | I32Load16U { .. }
                | I32Load16S { .. }
                | I32Load { .. } => "u32",
                I64Load8U { .. }
                | I64Load8S { .. }
                | I64Load16U { .. }
                | I64Load16S { .. }
                | I64Load32U { .. }
                | I64Load32S { .. }
                | I64Load { .. } => "u64",
                _ => return None,
            };
            let signed = matches!(
                body[2].0,
                I32Load8S { .. }
                    | I32Load16S { .. }
                    | I64Load8S { .. }
                    | I64Load16S { .. }
                    | I64Load32S { .. }
            );
            let storage = if signed { 'i' } else { 'u' };
            let read = format!("{storage}{}::from_le_bytes(*word) as {kind}", width * 8);
            let combine = match body[3].0 {
                I32Add | I64Add => format!("sum.wrapping_add({read})"),
                I32Sub | I64Sub => format!("sum.wrapping_sub({read})"),
                I32Mul | I64Mul => format!("sum.wrapping_mul({read})"),
                I32And | I64And => format!("sum & {read}"),
                I32Or | I64Or => format!("sum | {read}"),
                I32Xor | I64Xor => format!("sum ^ {read}"),
                _ => return None,
            };
            let setup = format!("let s=x[{src}].saturating_add({offset});");
            let advance_src = bump(src, memory.memory64);
            let action = format!(
                "let words={buffer}[s as usize..(s+bytes) as usize].as_chunks::<{width}>().0;
                    x[{dst}]=words.iter().fold(x[{dst}] as {kind},|sum,word|{combine}) as u64;
                    {advance_src}"
            );
            (width, setup, "len.saturating_sub(s)".to_string(), action)
        }
        _ => {
            let LocalGet { local_index: src } = body[1].0 else {
                return None;
            };
            let from = offset;
            let (out, to, di) = store(&body[3].0)?;
            let target = m.memories.get(di)?;
            if target.shared {
                return None;
            }
            let advance_dst = bump(dst, target.memory64);
            let (first, second) = body[4..].split_at(4);
            if src == counter
                || src == dst
                || width != out
                || !((advance(first, src, width) && advance(second, dst, width))
                    || (advance(first, dst, width) && advance(second, src, width)))
            {
                return None;
            }
            let advance_src = bump(src, memory.memory64);
            let setup = format!(
                "let s=x[{src}].saturating_add({from});let d=x[{dst}].saturating_add({to});"
            );
            // A forward loop can see prior writes only within the same
            // memory. Separate memories may also have different widths.
            let (span, copy) = if di == index {
                (
                    "if d<=s {len.saturating_sub(s)} else {len.saturating_sub(d).min(d-s)}"
                        .to_owned(),
                    format!("{buffer}.copy_within(s as usize..(s+bytes) as usize,d as usize);"),
                )
            } else {
                let limit = length_of(di, target.memory64);
                (
                    format!("len.saturating_sub(s).min(({limit}).saturating_sub(d))"),
                    format!("rt.copy_between({di},{index},d,s,bytes)?;"),
                )
            };
            (
                width,
                setup,
                span,
                format!("{copy}{advance_src}{advance_dst}"),
            )
        }
    };
    // Moving forward into the source can repeat previous writes. Limit a
    // single copy to the pointer distance, then re-read the modified bytes.
    Some(format!(
        "let len={length};
        {setup}
        let available={span};
        let funded=((x[{counter}] as u32).wrapping_sub(1) as u64).min(rt.limits.fuel/{cost})+1;
        let ready=funded.min(available/{width});
        if ready>1 {{
            let trips=if ready>=128 && rt.can_batch_without_poll(){{ready}}else{{ready.min({})}};
            let extra=trips-1;
            let bytes=trips*{width};
            rt.limits.fuel-=extra*{cost};
            {action}
            x[{counter}]=(x[{counter}] as u32).wrapping_sub((extra+1) as u32) as u64;
            x[{condition}]=x[{counter}];
        }} else {{",
        (1024 / cost).min(64)
    ))
}

fn pattern(value: u64, width: u32) -> (String, bool) {
    let byte = value as u8;
    let splat = value.to_le_bytes()[..width as usize]
        .iter()
        .all(|&b| b == byte);
    (format!("{value}u64"), splat)
}
