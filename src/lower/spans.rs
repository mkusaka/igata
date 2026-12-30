//! Reuse a checked slice when the first access already proves the end of
//! a private byte range. Later loads and stores stay in instruction order.
use super::*;
use crate::fold::Instruction;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
pub(super) struct Window {
    pub first: usize,
    pub low: u64,
    pub len: u64,
}

struct Run {
    base: u32,
    mem: u32,
    first: usize,
    low: u64,
    end: u64,
}

fn access(m: &Module, block: &[Instruction<'_>], raw: &[u8]) -> Option<(u32, u32, u64, u64)> {
    let ((_, pos, ..), before) = block.split_last()?;
    let tag = raw[*pos];
    if raw[*pos + 1] & 32 != 0 {
        return None; // array-backed memory operation
    }
    let address = if tag < 0x36 {
        before.last()?
    } else {
        let (value, operands) = before.split_last()?;
        if !matches!(
            value.0,
            LocalGet { .. } | I32Const { .. } | I64Const { .. } | F32Const { .. } | F64Const { .. }
        ) {
            return None;
        }
        operands.last()?
    };
    let LocalGet { local_index } = address.0 else {
        return None;
    };
    let mut r = BinaryReader::new(&raw[*pos + 1..], 0);
    let flags = r.read_var_u32().ok()?;
    let index = if flags & 64 != 0 {
        r.read_var_u32().ok()?
    } else {
        0
    };
    if m.memories.get(index as usize)?.shared {
        return None;
    }
    let offset = r.read_var_u64().ok()?;
    let width = match tag {
        0x2c | 0x2d | 0x30 | 0x31 | 0x3a | 0x3c => 1,
        0x2e | 0x2f | 0x32 | 0x33 | 0x3b | 0x3d => 2,
        0x29 | 0x2b | 0x37 | 0x39 => 8,
        _ => 4,
    };
    Some((local_index, index, offset, offset.checked_add(width)?))
}

pub(super) fn plan(
    m: &Module,
    ops: &[Instruction<'_>],
    starts: &BTreeSet<usize>,
    raw: &[u8],
    split: bool,
) -> BTreeMap<usize, Window> {
    let mut windows = BTreeMap::new();
    if split || !m.half.is_empty() || m.memories.iter().all(|mem| mem.shared) {
        return windows;
    }
    // A generated fragment may split a validated block at an arbitrary
    // instruction. Above the split threshold a slice could escape its arm.
    let mut run: Option<Run> = None;
    let mut uses = Vec::new();
    let mut start = 0;
    let mut finish = |run: &mut Option<Run>, uses: &mut Vec<usize>| {
        if let Some(r) = run.take()
            && !uses.is_empty()
        {
            let window = Window {
                first: r.first,
                low: r.low,
                len: r.end - r.low,
            };
            windows.insert(r.first, window);
            for i in uses.drain(..) {
                windows.insert(i, window);
            }
        }
    };
    for (i, (op, pos, _, dead)) in ops.iter().enumerate() {
        if starts.contains(&i) || *dead {
            finish(&mut run, &mut uses);
            start = i;
            if *dead {
                continue;
            }
        }
        match *op {
            LocalGet { .. }
            | Nop
            | Drop
            | Select
            | I32Const { .. }
            | I64Const { .. }
            | F32Const { .. }
            | F64Const { .. } => {}
            LocalSet { local_index } | LocalTee { local_index }
                if run.as_ref().is_none_or(|r| r.base != local_index) => {}
            _ if matches!(raw[*pos], 0x45..=0xc4) => {}
            _ if matches!(raw[*pos], 0x28..=0x3e) => {
                let Some((base, mem, low, end)) = access(m, &ops[start..=i], raw) else {
                    finish(&mut run, &mut uses);
                    continue;
                };
                if let Some(r) = &mut run
                    && base == r.base
                    && mem == r.mem
                    && end <= r.end
                    && r.end - low <= 4096
                {
                    r.low = r.low.min(low);
                    uses.push(i);
                } else {
                    finish(&mut run, &mut uses);
                    run = Some(Run {
                        base,
                        mem,
                        first: i,
                        low,
                        end,
                    });
                }
            }
            _ => finish(&mut run, &mut uses),
        }
    }
    finish(&mut run, &mut uses);
    windows
}
