# A proved function taken from a real emitted component

This check starts with a **historical, genuinely generated** Rust crate, not a hand-written version of the function. The [ordinary two-child receipt](../docs/verification-evidence/w03-env-children-experiment/existing-compiler-receipt.json) pins the emitting binary, WAT, generated files, additional Cargo lock and downstream driver. Its ordinary Rust consumer executed 26 assertions. This does **not** show that any particular n was exercised by that consumer.

The [origin manifest](w03_discriminant_origin.json) identifies a single 133-byte `fn discriminant(n: usize) -> usize` at lines 989–997 in that exact emitted `src/lib.rs`. All 11 emitted files, plus the separately pinned driver and Cargo.lock, matched. The actual consumer binary matched its digest and ELF64 little-endian x86-64 header. Deleting the ghost return binder and contract in the [verification overlay](w03_discriminant.rs) reconstructs the [exact function bytes](w03_discriminant_actual.rs.txt); the entire executable body is byte-identical. The [later fresh run](../docs/verification-evidence/w03-env-children-hosted-observation.json) checked inclusion of a newer complete runtime template containing the same function. That is **not** a claim that the entire newer generated crate equals the historical one.

For **every usize input, without a precondition**, Verus proves the function returns 1, 2 or 4 bytes and selects the smallest of those widths with sufficient tag capacity for counts through 2^32. Larger counts return 4, which does not make them valid variant types. Zero selects 1; that does not assert zero variants are legal. The harness verifies 0, 256, 257, 65,536, 65,537 and usize::MAX. It neither presumes 64-bit words nor uses a target-size axiom. Verus proves the supported usize width is 32 or 64; the retained ordinary artifact itself was 64-bit.

Three [executable mutants](w03_discriminant_negative.rs) keep the same precondition-free contract: change `<=256` or `<=65536` to a strict bound, or return 2 instead of 4 in the widest branch. Each fails only its own postcondition. These are mutations of **bodies**, not intentionally false contracts on a replacement model.

From `verification`, using pinned Verus 0.2026.12.27.fb52791:

```sh
python3 -B check_w03_discriminant.py
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_discriminant.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_discriminant_negative.rs
```

The first command checks the pinned receipt, recorded bytes, ghost erasure and exact mutant edits offline. Add `--guest DIR` to check the full retained historical output, which was supplied in the recorded run. The [verification receipt](w03_discriminant_evidence.json) includes both raw solver outputs and the first unsuccessful proof-harness attempt. Positive **3 verified, 0 errors**; negative **3 verified, 3 errors**, exit 1, solely the three expected contract failures.

This is an executable helper contract, not a proof of complete variant layout, of actual call-site selection/emitter correctness, of end-to-end Wasm equivalence, or of automatic downstream proof emission. Nothing changes in normal Cargo output.
