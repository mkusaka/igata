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

fn header(counter: u32, cost: usize, test: &Operator<'_>) -> String {
    let mask = if matches!(test, I32Eqz) {
        " as u32 as u64"
    } else {
        ""
    };
    let cap = (1024 / cost - 1).min(63);
    format!(
        "let extra=(x[{counter}]{mask}).wrapping_sub(1).min({cap}).min(rt.limits.fuel/{cost});
        rt.limits.fuel-=extra*{cost};
        for _ in 0..=extra{{"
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
            batches.insert(start, header(*counter, end + 1 + 3, test));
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
    Some((start, header(*counter, checks + body.len() + 4, test)))
}
