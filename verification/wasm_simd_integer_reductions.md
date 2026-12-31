# Independent standard SIMD integer reductions

`v128.any_true` is exactly existence of a nonzero byte; integer `all_true` is exactly that every lane (8/16/32/64-bit width) has nonzero bits. A recursive `bitmask` forms each sign bit in lower i32 bit positions by lane index. The proof characterizes all 32 mask bits for valid input width including zeros in all unused high bits. No generated/native frame, runtime fuel, trap, or compiler-wide semantics claim.

Pinned Verus 209/0 positive (199 previous obligations rechecked, 10 observed additions), 209/7 strict false contracts. Original 208/1 lane-count assertion failure retained by source/log digest; only the four admitted width case hints changed.
