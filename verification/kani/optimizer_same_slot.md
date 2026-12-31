# Exact optimizer same-slot predicate: Hosted bounded model check passed

The Verus version used by the independent source proof cannot parse the actual or-pattern plus match guard in the current `reduce` implementation. This harness does not replace that expression with a normalized substitute. It extracts the exact ordinary Rust `Value` enum and `let same = matches!(... if a==b);` statement from the pinned actual `src/lower/expressions.rs`, requiring unambiguous unchanged fragments and preserving each exactly once in the positive candidate.

The independent expected predicate is true precisely for two `Slot` shapes with the same index or two `Word` shapes with the same index. The harness supplies each of the six real enum shapes; slot indices are arbitrary `usize` and raw bits arbitrary `u64` in the Kani harness. The three text variants carry empty strings because the exact predicate never reads their contents. Five Kani covers distinguish equal Slot, equal Word, unequal Slot, same-index mixed Slot/Word, and two text operands. The targeted proof does not show that potentially deferred reads from equal-shaped expressions observe the same historical version of a local, or that effect barriers/flushes are correct.

## Local ordinary wiring only

`optimizer_same_slot_initial_preparation.json` records the exact current source revision, enum and statement hashes, candidate digests, Rust version, and ordinary test status.

- Positive exact original shape/statement: 1,296 finite cases, pass, exit 0.
- Negative ordinary variants: swapped index predicate, admitting equal-index Slot/Word alias, admitting text terms as slot identity. Each compiled as ordinary Rust and failed the labeled intended check, exit 101.
- **Initial local Kani status: prepared, NOT EXECUTED locally.** The isolated pinned Kani runtime/toolchain was unavailable locally due to storage limits. Ordinary smoke cases do not count as symbolic or formal success, and a compilation error would not count as a verified negative.

Preparation (the selected source must be an unchanged file from a Git commit):

```sh
python3 verification/kani/optimizer_same_slot.py --output /new/path/kani-optimizer
```

After the existing dedicated Kani lane has installed pinned version 0.69.0, run the separate proof-only candidates under its strict common result parser:

```sh
python3 verification/kani/optimizer_same_slot.py --output /new/path/kani-optimizer --run-kani
```

The symbolic check must validate the positive labeled property and all five covers, and reject each deliberate mutation on the one intended property without unknown/unrelated failures. The following historical Hosted run completed this bounded predicate check; each newer source version still needs matching proof evidence. No normal compiler build dependency or emitted runtime instrumentation is introduced. No workflow changes are included in this preparation; the integration owner may wire the command into the existing isolated Kani workflow.

## Hosted Kani receipt (actual completed run)

GitHub Actions [run 52979634611](https://github.com/mkusaka/igata/actions/runs/52979634611), [job 164035347502](https://github.com/mkusaka/igata/actions/runs/52979634611/job/164035347502), head `e50aa9eb645559286629b10a34aadb01cbad7a8b741f9b04cabba6f7dc3308e8`, completed successfully. The decoded job log's strict parser receipt, separately confirmed successful job/step and artifact metadata, is preserved in `optimizer_same_slot_hosted_evidence.json`. It records original source/enum/statement/candidate hashes and Kani 0.69.0 (standalone), CBMC 6.11.0.

| Candidate | Properties | Exit | Intended failures | Covers |
| --- | ---: | ---: | ---: | ---: |
| Exact original | 154 | 0 | 0 | 5/5 |
| Wrong index | 154 | 1 | 1 | 5/5 |
| Wrong mixed Word/Slot alias | 154 | 1 | 1 | 5/5 |
| Wrong Term alias | 166 | 1 | 1 | 5/5 |

Every negative was rejected exclusively on the labeled same-slot property; the strict runner rejects missing, undetermined, or unintended properties. The artifact [18335698200](https://github.com/mkusaka/igata/actions/runs/52979634611/artifacts/18335698200) was published successfully with SHA-256 `80aaca54505e7645d2541c32577053c8a60066883c5464926265cd1d2b796edd` per provider metadata; the archive itself was not downloaded for this receipt.

This verifies the exact shape/index predicate within the bounded harness. The optimizer's deferred slot-version relationship, text evaluation, mutation/flush ordering, effect barriers, and general compiler equivalence remain unproved.
