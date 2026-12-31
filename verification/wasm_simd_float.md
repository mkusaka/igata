# Independent SIMD floating-point lane cut

The source model projects each 16-byte vector into either four f32 or two f64 lanes through little-endian extraction/packing. It proves:
- per-lane scalar add/sub/mul/div result admissibility, and existence of an admitted whole-vector witness;
- per-lane equality with that witness for non-NaN or deterministic-profile results, leaving ordinary NaN bit patterns nondeterministic;
- abs/neg preserves the lane magnitude (including NaN payload); comparison outputs an all-ones or zero integer lane mask; min/max reflects the independent scalar signed-zero and NaN rules;
- a typed two-input vector-stack arithmetic step advances the exact PC, retains the stack prefix, locals and projected store, and yields the given admitted result.

Actual Verus **410 verified, 0 errors, exit 0** (398 previously verified scalar arithmetic obligations rechecked, 12 added). The initial 407/2 run failed on quantifier instantiation and a constant bitwise identity. Only proof hints changed; all contracts remain identical. Strict negative **410 verified, 8 intended false postconditions, exit 1, no unrelated errors** covers totality, conditional uniqueness, abs/neg magnitude, scalar-vs-vector mask, NaN compare, signed-zero min and PC.

Run `verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 verification/wasm_simd_float.rs`. All exact input/output case hashes and negative gate are in the evidence JSON.

This does not yet prove full bytewise extensionality/whole-vector uniqueness, actual native/generated SIMD arithmetic, floating square root/rounding-to-integral/conversions, relaxed SIMD, arbitrary mixed-type validation/runtime or whole compiler refinement. No ordinary Cargo or runtime dependency change.
