# Independent SIMD float sign, comparisons, and standard min/max

For f32x4 and f64x2, the lane relations for abs/neg (including NaN bit payloads) and all six comparisons yield a unique complete 16-byte output. Negation twice returns the original bits; abs twice returns the same abs result. With either NaN operand, only Ne produces an all-ones lane mask. Standard min/max yields a total result and complete-byte uniqueness with the deterministic profile or non-NaN operands at all lanes; opposite signed zero min is negative zero and max positive zero.

Pinned Verus: 430/0 positive (418 base obligations rechecked), 430/7 strict basic controls. The initial collective negative failed the strict gate because the double-negation false claim hit the solver resource limit. Its original source/log digests are preserved and that attempt is not counted. The separate `wasm_simd_float_misc_whole_neg_bridge` proves exact opaque equivalence and tests the same predicate without expanding the nested vector relation.

No pseudo-min/max, relaxed SIMD, native code, frame/fuel, or general compiler-refinement claim.
