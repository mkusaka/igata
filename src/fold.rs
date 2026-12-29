//! Local constant evaluation on validated slot IR. Removed operations become
//! no-ops so branch indices, debug offsets and original block fuel stay stable.
use crate::{binary, unary};
use std::collections::BTreeSet;
use wasmparser::Operator::{self, *};

pub(crate) type Instruction<'a> = (Operator<'a>, usize, usize, bool);

pub(crate) fn simplify(ops: &mut [Instruction<'_>], starts: &BTreeSet<usize>, raw: &[u8]) {
    let mut known = Vec::<(usize, u64)>::new();
    for i in 0..ops.len() {
        let (_, pos, top, dead) = ops[i];
        if starts.contains(&i) || dead {
            known.clear()
        }
        if dead {
            continue;
        }
        let tag = raw[pos];
        match ops[i].0 {
            I32Const { value } => known.push((i, value as u32 as u64)),
            I64Const { value } => known.push((i, value as u64)),
            LocalGet { local_index } if i > 0 && !starts.contains(&i) => {
                if let LocalSet { local_index: prev } = ops[i - 1].0
                    && prev == local_index
                {
                    ops[i - 1].0 = LocalTee { local_index };
                    ops[i].0 = Nop;
                }
                known.clear();
            }
            Drop if !known.is_empty() => {
                let (prev, _) = known.pop().unwrap();
                ops[prev].0 = Nop;
                ops[i].0 = Nop;
            }
            _ if matches!(tag,0x45|0x50|0x67..=0x69|0x79..=0x7b|0xa7|0xac|0xad|0xc0..=0xc4)
                && !known.is_empty() =>
            {
                let (prev, val) = known.pop().unwrap();
                let value = unary(tag, val).expect("total integer operator");
                ops[prev].0 = Nop;
                ops[i].0 = I64Const {
                    value: value as i64,
                };
                ops[i].2 = top - 1;
                known.push((i, value));
            }
            _ if matches!(tag,0x46..=0x4f|0x51..=0x5a|0x6a..=0x78|0x7c..=0x8a)
                && known.len() >= 2 =>
            {
                let (rhs, b) = known.pop().unwrap();
                let (lhs, a) = known.pop().unwrap();
                if let Ok(value) = binary(tag, a, b) {
                    ops[lhs].0 = Nop;
                    ops[rhs].0 = Nop;
                    ops[i].0 = I64Const {
                        value: value as i64,
                    };
                    ops[i].2 = top - 2;
                    known.push((i, value));
                } else {
                    // A divide trap must remain at runtime after earlier effects.
                    known.clear();
                }
            }
            _ => known.clear(),
        }
    }
}
