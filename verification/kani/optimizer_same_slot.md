# Exact optimizer same-slot predicate: prepared, not model-checked

The Verus version used by the independent source proof cannot parse the actual or-pattern plus match guard in the current `reduce` implementation. This harness does not replace that expression with a normalized substitute. It extracts the exact ordinary Rust `Value` enum and `let same = matches!(... if a==b);` statement from the pinned actual `src/lower/expressions.rs`, requiring unambiguous unchanged fragments and preserving each exactly once in the positive candidate.

The independent expected predicate is true precisely for two `Slot` shapes with the same index or two `Word` shapes with the same index. The harness supplies each of the six real enum shapes; slot indices are arbitrary `usize` and raw bits arbitrary `u64` in the Kani harness. The three text variants carry empty strings because the exact predicate never reads their contents. Five Kani covers distinguish equal Slot, equal Word, unequal Slot, same-index mixed Slot/Word, and two text operands. The targeted proof does not show that potentially deferred reads from equal-shaped expressions observe the same historical version of a local, or that effect barriers/flushes are correct.

## Local ordinary wiring only

`optimizer_same_slot_initial_preparation.json` records the exact current source revision, enum and statement hashes, candidate digests, Rust version, and ordinary test status.

- Positive exact original shape/statement: 1,296 finite cases, pass, exit 0.
- Negative ordinary variants: swapped index predicate, admitting equal-index Slot/Word alias, admitting text terms as slot identity. Each compiled as ordinary Rust and failed the labeled intended check, exit 101.
- **Kani model-check status: prepared, NOT EXECUTED.** The isolated pinned Kani runtime/toolchain is unavailable locally due to storage limits. Ordinary smoke cases do not count as symbolic or formal success, and a compilation error would not count as a verified negative.

Preparation (the selected source must be an unchanged file from a Git commit):

```sh
python3 verification/kani/optimizer_same_slot.py --output /new/path/kani-optimizer
```

After the existing dedicated Kani lane has installed pinned version 0.69.0, run the separate proof-only candidates under its strict common result parser:

```sh
python3 verification/kani/optimizer_same_slot.py --output /new/path/kani-optimizer --run-kani
```

The symbolic check must validate the positive labeled property and all five covers, and reject each deliberate mutation on the one intended property without unknown/unrelated failures. Until that run completes, the selector predicate is not formally verified. No normal compiler build dependency or emitted runtime instrumentation is introduced. No workflow changes are included in this preparation; the integration owner may wire the command into the existing isolated Kani workflow.
