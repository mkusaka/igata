# Independent scalar IEEE arithmetic: admissible witness and uniqueness

This cut reuses the exact previously checked add/sub/mul/div arithmetic relation, retargeting only its nested rounding module to the independently proved total rational nearest-even relation. Erasing the appended totality proof and reversing that single header retarget reproduced the previous arithmetic source byte for byte (hash in the receipt).

For arbitrary same-format f32/f64 input bit patterns:
- finite add, sub, mul and div use exact rational scaled magnitudes, with signed zero rules and rounded finite/overflow results;
- infinity and divide-by-zero cases are explicit, including opposite-sign infinity addition and zero/zero or infinity/infinity invalid arithmetic;
- an admissible result always exists under either floating profile;
- the result is unique for non-NaN cases or the deterministic profile. Ordinary NaN cases may have multiple admitted bit patterns; the positive canonical witness is not a restriction on that set.

Actual Verus run: **398 verified, 0 errors, exit 0**. This includes 383 previously checked round-total obligations and 11 prior arithmetic obligations rechecked through the retargeted import; four new obligations. Strict negative run: **399 verified, 7 intended false postconditions, exit 1**, with no unrelated errors. The negative cases reject non-totality, false ambiguity for deterministic/non-NaN arithmetic, ordinary NaN sign restriction, invalid opposite infinities and signed-zero/division claims.

Run in repo root:

`verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 verification/wasm_float_arithmetic_total.rs`

The negative file is intentionally rejected under the same options; the exact acceptance and all input hashes are in the evidence JSON.

This independent source theorem does not prove native/generated Rust float operations, full engine/validation/whole-compiler equivalence, floating square root, fused operations, or relaxed SIMD. The ordinary Cargo package is unchanged.
