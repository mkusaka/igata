//! Fuse pre-tested integer countdowns after the ordinary zero check.
//! The first body's tick stays in place. Later trips include the skipped
//! entry test in their charge. The final zero test still executes normally.
use crate::{Module, fold::Instruction};
use std::collections::{BTreeMap, BTreeSet};
use wasmparser::{BlockType, Operator, Operator::*};

fn pure(raw: &[u8], body: &[Instruction<'_>], counter: u32) -> bool {
    body.iter().all(|(op, pos, _, dead)| {
        !dead
            && match *op {
                LocalSet { local_index } | LocalTee { local_index } => local_index != counter,
                _ => super::total_integer(raw[*pos]),
            }
    })
}

fn decrement(test: &Operator<'_>, literal: &Operator<'_>, step: &Operator<'_>) -> bool {
    matches!(
        (test, literal, step),
        (I32Eqz, I32Const { value: 1 }, I32Sub)
            | (I32Eqz, I32Const { value: -1 }, I32Add)
            | (I64Eqz, I64Const { value: 1 }, I64Sub)
            | (I64Eqz, I64Const { value: -1 }, I64Add)
    )
}

// Rotation distributes over a bitwise reduction. Four updates of
// a = rot(a) OP n are equivalent to rot^4(a) OP rot^3(n) OP
// rot^2(n-1) OP rot(n-2) OP (n-3). The rotated terms no longer
// depend on a. Always retain a scalar suffix, including the last
// trip, for scratch slots, locals and ordinary dispatch accounting.
fn rotated(body: &[Instruction<'_>], counter: u32, tail: bool) -> Option<String> {
    let (body, dest) = if tail {
        if counter != 1 {
            return None;
        }
        let mut rest = body;
        // Constants written only to fresh locals cannot affect the
        // parameters. Self-tail dispatch resets them before each trip.
        while let [
            (I32Const { .. } | I64Const { .. }, ..),
            (LocalSet { local_index }, ..),
            more @ ..,
        ] = rest
        {
            if *local_index <= counter {
                return None;
            }
            rest = more;
        }
        (rest, 0)
    } else {
        let [ops @ .., (LocalSet { local_index }, ..)] = body else {
            return None;
        };
        (ops, *local_index)
    };
    let [
        (LocalGet { local_index: acc }, ..),
        (amount, ..),
        (rotation, ..),
        (
            LocalGet {
                local_index: source,
            },
            ..,
        ),
        (op, ..),
    ] = body
    else {
        return None;
    };
    if *acc != dest || *source != counter || dest == counter {
        return None;
    }
    let (ty, k) = match amount {
        I32Const { value } => ("u32", *value as u32 & 31),
        I64Const { value } => ("u64", *value as u32 & 63),
        _ => return None,
    };
    let rot = match rotation {
        I32Rotl | I64Rotl => "rotate_left",
        I32Rotr | I64Rotr => "rotate_right",
        _ => return None,
    };
    let combine = match op {
        I32Xor | I64Xor => "^",
        I32Or | I64Or => "|",
        I32And | I64And => "&",
        _ => return None,
    };
    Some(format!(
        "let prefix=extra&!3;
         let mut a=x[{dest}] as {ty};
         let mut n=x[{counter}] as {ty};
         for _ in 0..prefix/4{{
             a=a.{rot}({r4}){combine}n.{rot}({r3})
               {combine}n.wrapping_sub(1).{rot}({r2})
               {combine}n.wrapping_sub(2).{rot}({k})
               {combine}n.wrapping_sub(3);
             n=n.wrapping_sub(4);
         }}
         x[{dest}]=a as u64;
         x[{counter}]=n as u64;
         for _ in prefix..=extra{{",
        r4 = k * 4,
        r3 = k * 3,
        r2 = k * 2
    ))
}

fn header(
    counter: u32,
    cost: usize,
    test: &Operator<'_>,
    body: &[Instruction<'_>],
    tail: bool,
) -> String {
    let mask = if matches!(test, I32Eqz) {
        " as u32 as u64"
    } else {
        ""
    };
    let cap = (1024 / cost - 1).min(63);
    let opening = rotated(body, counter, tail);
    let opening = opening.as_deref().unwrap_or("for _ in 0..=extra{");
    format!(
        "let extra=(x[{counter}]{mask}).wrapping_sub(1).min({cap}).min(rt.limits.fuel/{cost});
        rt.limits.fuel-=extra*{cost};
        {opening}"
    )
}

pub(super) fn loops(
    ops: &[Instruction<'_>],
    starts: &BTreeSet<usize>,
    raw: &[u8],
    batches: &mut BTreeMap<usize, String>,
) {
    for &start in starts.range(4..) {
        let [
            (
                Loop {
                    blockty: BlockType::Empty,
                },
                ..,
            ),
            (
                LocalGet {
                    local_index: counter,
                },
                ..,
            ),
            (test @ (I32Eqz | I64Eqz), ..),
            (BrIf { relative_depth }, ..),
        ] = &ops[start - 4..start]
        else {
            continue;
        };
        // The zero case must leave this loop. A branch to depth zero
        // instead spins on zero and never enters its arithmetic body.
        if *relative_depth == 0 || ops[start - 4..start].iter().any(|op| op.3) {
            continue;
        }
        let Some(end) = ops[start..]
            .iter()
            .take(64)
            .position(|op| matches!(op.0, Br { relative_depth: 0 }))
        else {
            continue;
        };
        let [
            body @ ..,
            (LocalGet { local_index: from }, ..),
            (literal, ..),
            (step, ..),
            (LocalSet { local_index: to }, ..),
        ] = &ops[start..start + end]
        else {
            continue;
        };
        if counter == from
            && from == to
            && decrement(test, literal, step)
            && starts
                .range((start + 1)..(start + end + 1))
                .next()
                .is_none()
            && pure(raw, body, *counter)
        {
            batches.insert(start, header(*counter, end + 1 + 3, test, body, false));
        }
    }
}

/// Match a zero base case followed by a straight-line self-tail transfer.
/// The last argument must decrement the original last parameter. Fresh i32
/// locals tested on entry are zero on every iteration, so their guarded
/// exits can also be skipped. No branch may enter the middle of this path.
pub(super) fn tail(
    m: &Module,
    id: u32,
    ops: &[Instruction<'_>],
    starts: &BTreeSet<usize>,
    raw: &[u8],
) -> Option<(usize, String)> {
    if ops.len() > 64 || m.wide || !m.continuations.is_empty() {
        return None;
    }
    let [
        (
            LocalGet {
                local_index: counter,
            },
            ..,
        ),
        (test @ (I32Eqz | I64Eqz), ..),
        (
            If {
                blockty: BlockType::Empty,
            },
            ..,
        ),
        rest @ ..,
    ] = ops
    else {
        return None;
    };
    let params = m.sig(id).params().len();
    if *counter as usize + 1 != params {
        return None;
    }
    let end = rest.iter().position(|op| matches!(op.0, End))?;
    let [result @ .., (Return, ..)] = &rest[..end] else {
        return None;
    };
    if result.iter().any(|op| !super::total_integer(raw[op.1])) {
        return None;
    }
    let mut start = 3 + end + 1;
    let mut checks = 3;
    while let [
        (LocalGet { local_index }, ..),
        (
            If {
                blockty: BlockType::Empty,
            },
            ..,
        ),
        (Unreachable, ..),
        (End, ..),
        ..,
    ] = &ops[start..]
    {
        if (*local_index as usize) < params {
            return None;
        }
        start += 4;
        checks += 2;
    }
    let [
        body @ ..,
        (LocalGet { local_index }, ..),
        (literal, ..),
        (step, ..),
        (ReturnCall { function_index }, ..),
        (End, ..),
    ] = &ops[start..]
    else {
        return None;
    };
    if counter != local_index
        || *function_index != id
        || !decrement(test, literal, step)
        || !starts.contains(&start)
        || starts.range(start + 1..ops.len() - 1).next().is_some()
        || !pure(raw, body, *counter)
    {
        return None;
    }
    Some((
        start,
        header(*counter, checks + body.len() + 4, test, body, true),
    ))
}
