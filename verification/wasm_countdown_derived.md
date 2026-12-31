# Inferring a loop invariant from the countdown Wasm fixture

The [deriver](generate_countdown_loop_invariant.py) extracts the exact byte-string WAT literal from the checked-in [countdown verifier](verify_countdown.py) via Python's syntax tree, without executing it. It parses the typed envelope, nested block/loop scopes, relative branch depths and stack effects. Each local assignment is symbolically evaluated as an affine expression over the loop-entry locals. The zero-tested local and backedge determine the candidate rank. Opposite constant deltas determine a primitive conserved linear combination; unsupported effects, widths, CFGs, signs and bridge profiles are rejected.

For this fixture the inferred change is **(remaining − 1, count + 1)**. The conserved integer sum gives both the unsigned no-wrap fact and a strictly decreasing rank. The normalized independent CFG has loop head 2 and exit 14 (not generated-dispatch PC labels); the continue path takes 12 source-interpreter steps. Those steps are not runtime fuel.

The [generated Verus artifact](wasm_countdown_derived.rs) builds the decoded instruction sequence and proves equality to the [independent interpreter's program](wasm_semantics.rs). For every u32 input, arbitrary initial store and every prefix of successful loop iterations, it connects the invariant to the actual independent small steps. It also emits a **verification-only reference Rust loop** with an invariant, termination measure and calls to the proved iteration lemma. No hand-supplied loop invariant or branch-target argument is accepted. The [negative clients](wasm_countdown_derived_negative.rs) challenge the conserved sum, rank direction, interior prefix and exit value.

```sh
python3 -B generate_countdown_loop_invariant.py
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 wasm_countdown_derived.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 wasm_countdown_derived_negative.rs
```

The [new receipt](wasm_countdown_derived_evidence.json) identifies the historical WAT and source, strict derivation controls and Verus observations. It is not fresh verification of the actual emitted countdown dispatcher. The [earlier emitted-artifact receipt](countdown_initial_evidence.json) used fixed annotations and is separate; missing artifact bytes are neither requested nor reconstructed. No generic CFG/loop coverage, ordinary Cargo integration, or native execution is claimed.

Actual results: 168 verified / 0 errors, and 168 verified / 4 intended postcondition errors with no other diagnostics of concern. Thirteen source/profile controls were independently rejected. Shared source-model obligations are not counted as fresh loop coverage.
