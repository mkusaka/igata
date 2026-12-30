//! Checked contiguous memory loops. Generate a guarded fast path alongside
//! the ordinary scalar block, preserving per-access trap order on failure.
use crate::{Module, fold::Instruction};
use wasmparser::{
    MemArg, MemArgTarget,
    Operator::{self, *},
};

fn advance(ops: &[Instruction<'_>], index: u32, width: i64) -> bool {
    matches!(ops, [
        (LocalGet { local_index: from }, ..), (literal, ..),
        (add, ..), (LocalSet { local_index: to }, ..)
    ] if *from == index && *to == index && match (literal,add) {
        // Validation ties the local type to the memory's address type.
        (I32Const { value }, I32Add) => *value == width as i32,
        (I64Const { value }, I64Add) => *value == width,
        (I32Const { value }, I32Sub) => value.wrapping_neg() == width as i32,
        (I64Const { value }, I64Sub) => value.wrapping_neg() == width,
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
    wide_counter: bool,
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
    // A descending loop can process a contiguous prefix down to address
    // zero. A static offset does not move that wrap boundary.
    let backwards = matches!(body[body.len() - 2].0, I32Sub | I64Sub)
        ^ matches!(
            body[body.len() - 3].0,
            I32Const {
                value: i32::MIN..=-1
            } | I64Const {
                value: i64::MIN..=-1
            }
        );
    // An i64 counter currently specializes only forward private memory64 fills.
    if wide_counter && (body.len() != 7 || !memory.memory64 || backwards) {
        return None;
    }
    let step = if backwards {
        -i64::from(width)
    } else {
        i64::from(width)
    };
    let descending = |local: u32, addr: &str, limit: &str| {
        format!(
            "if ({limit}).saturating_sub({addr})>={width} {{x[{local}].saturating_add({width})}} else {{0}}"
        )
    };
    let bump = |index, wide| {
        let update = if backwards { "sub" } else { "add" };
        let kind = if wide { "u64" } else { "u32" };
        format!("x[{index}]=(x[{index}] as {kind}).wrapping_{update}(bytes as {kind}) as u64;")
    };
    let cost = body.len() + if wide_counter { 7 } else { 5 };
    let batch = |setup: String, span: String, action: String| {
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
    };
    let (setup, span, action) = match body.len() {
        7 => {
            let advance_dst = bump(dst, memory.memory64);
            if !advance(&body[3..], dst, step) {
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
            if backwards {
                let span = descending(dst, "d", "len");
                let fill = emit(&format!("(d+{width}-bytes) as usize..(d+{width}) as usize"));
                return batch(
                    format!("let d=x[{dst}].saturating_add({offset});"),
                    span,
                    format!("let byte={value};{fill}{advance_dst}"),
                );
            }
            let single_fill = emit("d as usize..end");
            let chunk_fill = emit(&format!("at..at+{}", 64 * width));
            let (remaining, consume) = if wide_counter {
                (
                    format!("x[{counter}].wrapping_sub(1)"),
                    format!(
                        "x[{counter}]=x[{counter}].wrapping_sub(trips);
                        x[{condition}]=u64::from(x[{counter}]!=0);"
                    ),
                )
            } else {
                (
                    format!("(x[{counter}] as u32).wrapping_sub(1) as u64"),
                    format!(
                        "x[{counter}]=(x[{counter}] as u32).wrapping_sub(trips as u32) as u64;
                        x[{condition}]=x[{counter}];"
                    ),
                )
            };
            // Bound the full writable prefix once. Long fills can issue a
            // single slice operation only if interruption is impossible.
            // Otherwise keep fixed-size chunks and poll every 64 elements.
            // The block entry already consumed the first iteration's fuel.
            let chunk = 64 * width;
            debug_assert!(cost * 64 <= 1024);
            return Some(format!(
                "let d=x[{dst}].saturating_add({offset});
                let len={length};
                let funded=({remaining}).min(rt.limits.fuel/{cost})+1;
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
                    {consume}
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
                || !advance(&body[5..], src, step)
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
            if backwards {
                let span = descending(src, "s", "len");
                let action=format!("let words={buffer}[(s+{width}-bytes) as usize..(s+{width}) as usize].as_chunks::<{width}>().0;
                    x[{dst}]=words.iter().rev().fold(x[{dst}] as {kind},|sum,word|{combine}) as u64;
                    {advance_src}");
                return batch(setup, span, action);
            }
            let action = format!(
                "let words={buffer}[s as usize..(s+bytes) as usize].as_chunks::<{width}>().0;
                    x[{dst}]=words.iter().fold(x[{dst}] as {kind},|sum,word|{combine}) as u64;
                    {advance_src}"
            );
            (setup, "len.saturating_sub(s)".to_string(), action)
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
                || !((advance(first, src, step) && advance(second, dst, step))
                    || (advance(first, dst, step) && advance(second, src, step)))
            {
                return None;
            }
            let advance_src = bump(src, memory.memory64);
            let setup = format!(
                "let s=x[{src}].saturating_add({from});let d=x[{dst}].saturating_add({to});"
            );
            if backwards {
                let source = descending(src, "s", "len");
                let dest = descending(dst, "d", &length_of(di, target.memory64));
                let mut span = format!("({source}).min({dest})");
                // When destination precedes source, later loads can see
                // earlier stores. Recheck after one pointer distance.
                let copy = if di == index {
                    span.push_str(".min(if d<s {s-d} else {u64::MAX})");
                    format!(
                        "{buffer}.copy_within((s+{width}-bytes) as usize..(s+{width}) as usize,(d+{width}-bytes) as usize);"
                    )
                } else {
                    format!("rt.copy_between({di},{index},d+{width}-bytes,s+{width}-bytes,bytes)?;")
                };
                return batch(setup, span, format!("{copy}{advance_src}{advance_dst}"));
            }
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
            (setup, span, format!("{copy}{advance_src}{advance_dst}"))
        }
    };
    batch(setup, span, action)
}

fn pattern(value: u64, width: u32) -> (String, bool) {
    let byte = value as u8;
    let splat = value.to_le_bytes()[..width as usize]
        .iter()
        .all(|&b| b == byte);
    (format!("{value}u64"), splat)
}
