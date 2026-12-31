# Independent standard signed SIMD i16 dot

The [WebAssembly 3.0 vector dot operator](https://webassembly.github.io/spec/core/exec/numerics.html#op-ivdot) for standard signed i16x8 inputs widens both signed halfwords, forms adjacent products and sums modulo 2^32. This independent model proves every signed i16 product fits i32 with exact signed encoding readback, the complete vector is total and unique, and repeated minimum pairs yield the wrapped 0x80000000 output in each of four i32 lanes.

Pinned Verus 253/0 positive (244 prior obligations rechecked, nine observed additional), 253/4 strict intended false postconditions. The original 251/1 concrete lane equality assertion failure is retained by hashes; only low-word/readback proof hints changed. No actual emitted/native SIMD, frame/fuel or general compiler-correctness claim.
