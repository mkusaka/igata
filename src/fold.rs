//! Local constant evaluation on validated slot IR. Removed operations become
//! no-ops so branch indices, debug offsets and original block fuel stay stable.
use crate::{binary, unary};
use std::collections::{BTreeMap, BTreeSet};
use wasmparser::Operator::{self, *};

pub(crate) type Instruction<'a> = (Operator<'a>, usize, usize, bool);

pub(crate) fn simplify(ops: &mut [Instruction<'_>], starts: &BTreeSet<usize>, raw: &[u8]) {
    let mut known = Vec::<(usize, u64)>::new();
    // Track local definitions only within straight-line numeric code.
    // A read that cannot be replaced makes its defining write live.
    let mut writes = BTreeMap::<u32, (usize, Option<u64>)>::new();
    for i in 0..ops.len() {
        let (_, pos, top, dead) = ops[i];
        if starts.contains(&i) || dead {
            known.clear();
            writes.clear();
        }
        if dead {
            continue;
        }
        let tag = raw[pos];
        match ops[i].0 {
            LocalSet { local_index } | LocalTee { local_index } => {
                let value = known.last().map(|&(_, value)| value);
                if let Some((old, _)) = writes.insert(local_index, (i, value)) {
                    // Preserve the value producer and any traps. An old tee
                    // also leaves its argument available to the operand stack.
                    ops[old].0 = match ops[old].0 {
                        LocalSet { .. } => Drop,
                        _ => Nop,
                    };
                }
            }
            LocalGet { local_index } => {
                if let Some(&(_, Some(value))) = writes.get(&local_index) {
                    ops[i].0 = I64Const {
                        value: value as i64,
                    };
                } else {
                    writes.remove(&local_index);
                }
            }
            _ if matches!(tag, 0x01|0x1a..=0x1c|0x41..=0xc4) => {}
            _ => writes.clear(),
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_constants_fold_but_overwritten_traps_still_execute() {
        let mut ops = [
            (I32Const { value: 5 }, 0, 2, false),
            (LocalSet { local_index: 0 }, 1, 3, false),
            (LocalGet { local_index: 0 }, 2, 2, false),
            (I32Const { value: 37 }, 3, 3, false),
            (I32Add, 4, 4, false),
            (LocalSet { local_index: 0 }, 5, 3, false),
            (LocalGet { local_index: 0 }, 6, 2, false),
            (I32Const { value: 0 }, 7, 3, false),
            (I32DivU, 8, 4, false),
            (LocalSet { local_index: 1 }, 9, 3, false),
            (I32Const { value: 1 }, 10, 2, false),
            (LocalSet { local_index: 1 }, 11, 3, false),
            (LocalGet { local_index: 1 }, 12, 2, false),
        ];
        simplify(
            &mut ops,
            &BTreeSet::from([0, 12]),
            &[
                0x41, 0x21, 0x20, 0x41, 0x6a, 0x21, 0x20, 0x41, 0x6e, 0x21, 0x41, 0x21, 0x20,
            ],
        );
        assert!(matches!(ops[1].0, Drop));
        assert!(matches!(ops[6].0, I64Const { value: 42 }));
        assert!(matches!(ops[8].0, I32DivU));
        assert!(matches!(ops[9].0, Drop));
        assert!(matches!(ops[12].0, LocalGet { .. }));
    }

    #[test]
    fn integer_chain_keeps_fuel_positions_and_surrounding_slots() {
        let mut ops = [
            (I32Const { value: -1 }, 0, 4, false),
            (I32Const { value: 1 }, 1, 5, false),
            (I32Add, 2, 6, false),
            (I32Eqz, 3, 5, false),
            (I32Const { value: 3 }, 4, 5, false),
            (Drop, 5, 6, false),
        ];
        simplify(
            &mut ops,
            &BTreeSet::from([0]),
            &[0x41, 0x41, 0x6a, 0x45, 0x41, 0x1a],
        );
        for (index, (op, pos, slot, dead)) in ops.iter().enumerate() {
            assert_eq!(*pos, index);
            assert!(!dead);
            if index == 3 {
                assert_eq!(*slot, 4);
                assert!(matches!(op, I64Const { value: 1 }));
            } else {
                assert!(matches!(op, Nop));
            }
        }
    }

    #[test]
    fn dynamic_predecessors_and_unreachable_stack_shapes_are_barriers() {
        let mut ops = [
            (I32Const { value: 1 }, 0, 0, false),
            (I32Const { value: 2 }, 1, 1, false),
            (I32Add, 2, 2, false),
            (I32Const { value: 3 }, 3, 0, true),
            (I32Const { value: 4 }, 4, 0, true),
            (I32Add, 5, 0, true),
            (Drop, 6, 0, true),
            (LocalSet { local_index: 2 }, 7, 4, false),
            (LocalGet { local_index: 2 }, 8, 3, false),
        ];
        simplify(
            &mut ops,
            &BTreeSet::from([0, 1, 8]),
            &[0x41, 0x41, 0x6a, 0x41, 0x41, 0x6a, 0x1a, 0x21, 0x20],
        );
        assert!(matches!(ops[2].0, I32Add));
        assert!(matches!(ops[5].0, I32Add));
        assert!(matches!(ops[6].0, Drop));
        assert!(matches!(ops[7].0, LocalSet { .. }));
        assert!(matches!(ops[8].0, LocalGet { .. }));
    }

    #[test]
    fn discarded_trapping_results_still_execute() {
        for (x, y) in [(i64::MIN, -1), (7, 0)] {
            let mut ops = [
                (I64Const { value: x }, 0, 0, false),
                (I64Const { value: y }, 1, 1, false),
                (I64DivS, 2, 2, false),
                (Drop, 3, 1, false),
            ];
            simplify(&mut ops, &BTreeSet::new(), &[0x42, 0x42, 0x7f, 0x1a]);
            assert!(matches!(ops[0].0, I64Const { .. }));
            assert!(matches!(ops[1].0, I64Const { .. }));
            assert!(matches!(ops[2].0, I64DivS));
        }
    }

    #[test]
    fn floats_and_vectors_do_not_reuse_integer_producers() {
        let mut ops = [
            (I32Const { value: i32::MIN }, 0, 0, false),
            (F32ReinterpretI32, 1, 1, false),
            (F32Abs, 2, 1, false),
            (I32ReinterpretF32, 3, 1, false),
            (I32Const { value: 1 }, 4, 1, false),
            (I32x4Splat, 5, 2, false),
            (Drop, 6, 2, false),
            (I32Eqz, 7, 1, false),
        ];
        simplify(
            &mut ops,
            &BTreeSet::new(),
            &[0x41, 0xbe, 0x8b, 0xbc, 0x41, 0xfd, 0x1a, 0x45],
        );
        assert!(ops.iter().all(|(op, _, _, _)| !matches!(op, Nop)));
    }
}
