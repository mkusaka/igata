# Exact terminal literal match Kani preparation (not yet model-checked)

The [Verus terminal proof](../optimizer_terminal.md) verifies the independent literal rule model and exact equal-source match, but pinned Verus does not support the actual literal match's combination of or-patterns and guards. This complementary **exact executable** Kani harness extracts the original Reduction enum, pass closure and terminal literal match byte-for-byte from the pinned actual compiler source. No normal compiler source is changed.

For each separate width 32/64, the harness admits arbitrary raw literal/other register bits, true literal side and valid arithmetic offset 0..14, masks the literal to the selected width, and compares every actual Some/None choice with the independent decision model. For a selected reduction it checks the source bit result and nontrapping behavior against independent ordinary-Rust integer semantic operations (including signed remainder -1 and shift masks). Each width has twelve input covers spanning all rule classes and one nonadmission. Changes to the source/template/candidates need re-admission. The earlier opcode/literal extraction, actual String evaluation, caller stack/purity/effect/metering and generic compiler refinement are separate.

## Actual ordinary preparation

**15,360 finite ordinary cases passed** under the exact pinned rustc; all five separate mutated executable literal matches were compiled and failed the intended labeled check (exit 101): left zero SUB accepted, signed DIV -1 incorrectly accepted, unsigned REM all-one accepted, too-narrow shift mask, multiplication by one selecting the wrong operand. Exact source/body/enum/template/candidate and ordinary-log hashes are in `optimizer_terminal_literal_preparation.json`.

This is actual finite wiring evidence only. **No local or Hosted Kani result has been run for this proof yet.** Verus's unsupported literal match is not a successful negative check, and the independent Verus literal theorem cannot stand in for the exact body. The isolated runner requires Kani 0.69.0 and the existing strict result inspector, enabling width-specific cases and precise labeled negative/covers; it only writes a completed aggregate if every actual symbolic case passes. Timeout/infrastructure termination and unexpected failure remain unverified.

```sh
python3 verification/kani/optimizer_terminal_literal.py --output /fresh/path/literal32
python3 verification/kani/optimizer_terminal_literal.py --output /fresh/path/literal32 --run-kani --width 32
# Use a separate fresh directory for --width 64.
```

For the initial preparation only, the runner supported a normal-filesystem capacity guard and used fresh tmpfs direct rustc outputs. Ordinary builds/runtime remain unaffected. Actual Hosted scheduling/receipts are separate from this preparation.
