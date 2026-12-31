# Abstract frozen SSA sequential writeback

The supplied writeback schedule contains valid unique touched-slot ordinals and covers exactly every touched slot. Each sequential update reads the frozen SSA archive, not the partially materialized frame. At every prefix, already written slots hold frozen final values and other slots retain the original frame. Intermediate frames need not equal the final frame and must not be exposed as complete.

Any valid complete order produces the same all-final materialize. Composed with the prior exact raw-slot pure assignment model, completed writeback equals the original modeled sequential full frame, with abstract external context unchanged.

Pinned Verus actual 18/0 (10 imported previous SSA obligations and 8 new) and 18/6 exactly named intended failed postconditions, unrelated zero: missing scratch, wrong late recomputation, observing incomplete intermediate as final, duplicate writeback, untouched slot and out-of-range index. Exact original and new source hashes and raw logs in receipt.

This is conditional on a supplied valid complete schedule, not proof of the actual emitter constructing or applying it. Actual String emission/source correspondence, external observer/barrier/Trap/fuel/native ABI, IO, scheduling and performance remain separate. No production source/runtime adoption.
