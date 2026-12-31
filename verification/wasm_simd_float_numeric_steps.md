# Independent unary numeric SIMD relation projection

The already verified standard integral rounding and signed/unsigned vector i32 conversions, and restricted relaxed truncation source values are linked to an independent vector-only `NumericVecFrame<S>` parametrized by any abstract Store S. Valid top vector and admissible output replace one vector with one result, advance pc once and preserve prefix, locals and Store without inspecting S. Distinct admitted choices give distinct Next states. Invalid shape, rejected choice and outside proven domain are separate. Ordinary R1 NaN/infinity/zero/out-of-range relaxed truncation cases remain outside this proof, **not** a Wasm invalid instruction, trap or result. No actual native/mixed scalar frame, process choices, resource/fuel or whole compiler proof.

Pinned Verus 473/0 positive (464 prior obligations rechecked, nine observed additions), 473/9 strict false postconditions, no warnings or other diagnostics.
