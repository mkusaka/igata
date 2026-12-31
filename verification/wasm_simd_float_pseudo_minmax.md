# Independent SIMD pseudo-min/max

The [WebAssembly 3.0 fpmin](https://webassembly.github.io/spec/core/exec/numerics.html#op-fpmin) and [fpmax](https://webassembly.github.io/spec/core/exec/numerics.html#op-fpmax) definitions select the second operand on the corresponding strict less comparison and otherwise preserve the first operand. The independent source model lifts these ordered selections to f32x4/f64x2 with whole 16-byte uniqueness. Unordered NaN operands and numeric ties retain exact first bits, including opposite signed zeros and arbitrary first NaN payload. This differs from the standard min/max relational NaN and zero tie semantics; relaxed variants are not part of this proof.

Pinned Verus: 425/0 positive (418 prior obligations rechecked, seven additional), 425/5 with exactly five intended false postconditions at pinned spans and no unrelated error. No claim about actual emitted SIMD/native runtime behavior, executor frame/fuel refinement, or whole compiler correctness.
