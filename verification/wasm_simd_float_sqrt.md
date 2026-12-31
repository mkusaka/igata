# Independent SIMD sqrt lane cut

The exact earlier generic SIMD packing proof prefix is retargeted to the scalar correctly-rounded squared-midpoint sqrt model's shared FloatBits. It constructs a permitted f32x4/f64x2 vector by mapping the independent scalar witness into each lane, proves per-lane admissibility and conditional uniqueness (deterministic profile or non-NaN sqrt case). Signed negative zero is preserved and a negative nonzero lane denotes a NaN result according to the scalar policy.

Actual Verus **409 verified, 0 errors, exit 0** (402 scalar sqrt + four prior generic packing obligations rechecked + three new lane-integration obligations). Four basic strict negatives independently **410 verified, 4 intended false postconditions, exit 1** (one extra witness), no unrelated errors. The original combined negative run hit rlimit on the quantified ordinary non-NaN lane control; it remains unaccepted and is not counted. A separate exact logical-equivalence wrapper proof and ordinary control are the follow-up.

No actual native/generated SIMD sqrt semantics or full vector uniqueness theorem for this unary operation yet; whole compiler/runtime refinement remains separate. Exact source/log/packing attribution in the evidence JSON, registry min409 positive/four validated basic negatives. Ordinary Cargo/runtime unchanged.
