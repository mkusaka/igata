# Exact optimizer Reduction::resolve value/dependency projection

The actual executable `Reduction::resolve` body is mechanically extracted from the pinned `src/lower/expressions.rs` file. The runner checks the exact whole-file SHA-256, the admitted source Value and Reduction enum shapes, unique body and exact body SHA-256, and that the executable body is present without rewriting in the proof overlay. The ordinary compiler remains unchanged.

The projection uses actual slot numbers and bit values; the opaque String variants are represented by u64 tokens, with an arbitrary mathematical token evaluation and token read set. Under valid slot indices and the explicit admitted precondition that a selected i32 `Term` already yields a low-word value, the actual body returns a valid projected value, evaluates a constant or exactly the chosen operand (full 64 bits or truncated low 32 bits), and has exactly the expected read dependency set (empty for a constant or the selected operand's reads). This covers the `Slot → Word`, `Choice → WordChoice`, and `Bits` low-word cases and preserves i64 slots. No extra read is attributed to the discarded operand.

This verifies the actual executable structural reduction **resolution**, not that the real `reduce` selected the correct reduction/constant, not the real String evaluation/read-set correspondence or term low-word admission, and not whole native emission, barriers, state/metering refinement or general compiler correctness.

Actual source pin `2c88c3b6a384f1910af82817aaf2f6bf70b8589b4a64ee299c23a5ce148c2f26`, body SHA-256 `2c70f09a12f5ce806523c52a67392705add8b156cae50a4bc610146f4440cbb7`. Pinned Verus 0.2026.12.27.fb52791 / Rust 1.100.1: **3 verified, 0 errors**, exit 0. Six deliberate wrong executable bodies each produce **2 verified, 1 error, exit 1**, precisely the named postconditions. Wrong operand chooses both wrong evaluation and wrong dependency set (two diagnostics); losing slot, Choice or Bits truncation, changing the constant and incorrectly truncating an i64 slot each fail the evaluation condition. There are seven intended postcondition diagnostics over six cases and no unrelated errors. The fail-closed runner checks exact counts and diagnostic targets, not merely nonzero exit.

```sh
python3 verification/verify_optimizer_resolve.py --verus /path/to/verus --out /fresh/proof/resolve
```

The exact template, actual source/body, generated case and raw-log hashes and proof command options are recorded in `optimizer_resolve_initial_evidence.json`. The initial run used only tmpfs proof output. Normal Cargo is unchanged; no additional runtime proof checks or unproved assumptions are introduced.
