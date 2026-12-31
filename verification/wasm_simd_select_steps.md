# Independent typed SIMD constants, integer splat and select steps

Link verified byte/vector mathematical values to a projected `SimdFrame`: `v128.const` pushes a valid immediate vector without consuming operands, integer splat consumes one correctly typed scalar, standard shuffle/swizzle (and fixed-choice relaxed swizzle) consume ordered pair, bitselect and fixed-choice relaxed lane select consume three ordered vectors. Valid output consumes precisely its arity and pushes one valid Vector; prefix, locals and Store preserved and pc advanced once. Invalid shape/width/type/immediate yields Invalid within the projection. Does not model float scalar splat, native process choice invariant, actual emitted/runtime frame/fuel/trap, or whole compiler correctness.

Pinned Verus 201/0 positive (194 earlier obligations rechecked, seven observed additions), 201/7 strict intended false postconditions.
