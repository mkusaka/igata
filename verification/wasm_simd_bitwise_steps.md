# Independent typed v128 bitwise projected steps

The already verified not/and/or/xor/andnot source values are linked to an independent `SimdFrame` projection. Unary consumes the top vector, binary consumes the top ordered pair, valid result replaces the consumed operands with exactly one `Vector`, preserving prefix, locals and Store and advancing pc once. Absent/malformed/wrong-typed inputs produce Invalid. No emitted/native execution, runtime frame/fuel/trap, or generalized compiler correctness claim.

Pinned Verus 195/0 positive (190 prior obligations rechecked, five observed additions), 195/6 strict false postconditions with only exact intended spans.
