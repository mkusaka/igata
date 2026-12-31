# Independent standard integer SIMD unary and rounded average

The source model admits integer abs/neg at 8/16/32/64-bit widths, byte popcount, and unsigned rounded average at i8/i16. Abs/neg preserve the modular signed minimum value and return the exact mathematical signed result otherwise. Byte popcount is bounded 0..8 with zero and all-ones controls. Unsigned rounded average is commutative and exactly ceiling of the two unsigned inputs divided by two, never an overflowing narrow sum. Total valid vectors have exact readback at every result lane.

Pinned Verus 208/0 positive (199 earlier obligations rechecked, nine observed additions), 208/8 intended false postconditions. The initial E0659 module ambiguity had no solver result; module qualification corrected it. Independent source math only, no actual emitted/native SIMD, runtime frame/fuel, or generalized compiler proof.
