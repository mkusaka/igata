# Independent SIMD floating round-to-integral lane cut

Reuse the exact previously checked generic little-endian SIMD packing proof prefix with the scalar integral rounding model's FloatBits type. Every f32x4/f64x2 lane gets its scalar ceil/floor/trunc/nearest-even admissible witness. This establishes an admitted 16-byte output for all valid vectors and conditional per-lane equality for every deterministic-profile result or non-NaN lane. Signed zero and NaN width behavior follow the independent scalar relation.

Actual Verus **434 verified, 0 errors, exit 0** (426 scalar integral + four prior generic packing obligations rechecked + four new integration obligations). Strict negative **434 verified, 5 intended false postconditions, exit 1**, zero unrelated errors. The controls reject non-totality, false deterministic/non-NaN lane ambiguity, lost negative zero and wrong NaN lane width. Exact packing prefix hash and identical-source attribution are recorded to avoid counting reused checks as new.

This is the independent source lane map, not actual native/generated SIMD rounding or full mixed-runtime/compiler correspondence. Whole-vector extensionality was proved in a separate SIMD arithmetic cut but not yet composed for this unary operation. No ordinary Cargo/runtime changes. Registry min434 positive/five intended negative.
