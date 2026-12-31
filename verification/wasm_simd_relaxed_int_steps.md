# Independent projected typed integer SIMD relation steps

This source-only lift consumes one to three exactly ordered vector operands from `SimdFrame`, independently checks shape and proposed-output validity, and distinguishes invalid shape from a well-shaped instruction with a rejected output. On success it preserves the stack prefix, locals and Store, advances pc by one, and pushes exactly one accepted result. The Q15, relaxed dot pair, relaxed dot-add and standard signed dot results use the already verified mathematical value relations and fixed abstract configuration.

Pinned Verus 265/0 positive (253 prior obligations rechecked, 12 observed additional); 265/8 strict false contracts, exact intended spans only. The initial 262/1 dot-add resource-limit outcome is not proof and is retained; two smaller proof lemmas preserve the contract. This is not an actual native/emitted SIMD frame, fuel, trap, scheduler or general compiler-correctness proof.
