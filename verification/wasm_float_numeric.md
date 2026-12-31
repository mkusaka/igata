# Independent exact finite dyadic values and float-to-integer source semantics

Binary32 and binary64 finite values have an exact integer magnitude in units of their respective minimum subnormal (2^-149 and 2^-1074). The exponent/fraction fields use unbounded mathematical integers, with the implicit leading one on normal encodings and no leading one for subnormal/zero. This follows the [WebAssembly numerical specification](https://webassembly.github.io/spec/core/exec/numerics.html), separately from Igata's native execution.

The source proofs derive the following:

- Every finite bit encoding has a nonnegative exact scaled magnitude; only a zero magnitude encoding has mathematical magnitude zero. For matching formats, ordered magnitude and equality correspond to the dyadic values despite arbitrary exponent/fraction fields. The signed numeric interpretation is equal for both signed zeros, and all six finite comparisons correspond to equality/order of those signed exact values.
- Float-to-int truncation computes the quotient of the nonnegative scaled magnitude by the unit denominator, then applies the sign. The actual proved quotient bounds establish toward-zero behavior. Conversion produces signed/unsigned i32 or i64 only when the resulting integer lies within the representable range, or traps on overflow. NaN has a distinct invalid-conversion trap; infinity is overflow. Saturating conversion produces zero for NaN, clamps infinity and out-of-range finite values, and never substitutes modular wrapping for clamping. Encoding the accepted result preserves the intended mathematical signed/unsigned integer.
- Exact normal powers of two derive from the power-addition identity. The proofs exercise negative fractional values (including -0.5 -> 0 and -1.5 -> -1) and positive/negative signed and unsigned boundaries at 2^31, 2^32, 2^63 and 2^64. The negative unsigned fractional case is not mistaken for out-of-range after truncation.
- Typed float-to-int transitions replace only the top operand with the requested integer width, advance PC, retain other stack/local/store state; conversion traps retain the original store. Empty, non-float and wrong source-width operands are invalid.

## Actual verification

Pinned Verus 0.2026.12.27.fb52791, Rust 1.100.1-x86_64-unknown-linux-gnu, bundled Vstd (including the documented integer division/remainder lemmas), command options `--crate-type lib --num-threads 1 --no-cheating --multiple-errors 10`. No unproved assumption or axiom was added.

- `wasm_float_numeric.rs`: **346 verified, 0 errors, exit 0** (307 previously established float/atomic/table/memory/core obligations and 39 additional exact numeric/conversion obligations).
- `wasm_float_numeric_negative.rs`: **346 verified, 10 errors, exit 1**. Incorrect floor instead of truncation, incorrect treatment of negative small unsigned input, signed/unsigned endpoints and saturating wrap were rejected.
- `wasm_float_numeric_special_negative.rs`: **350 verified, 10 errors, exit 1** (four additional fixture/bit-vector witnesses). Wrong NaN and infinity trap/clamp behavior, signed-zero inequality, subnormal collapse and negative finite ordering were rejected.
- `wasm_float_numeric_state_negative.rs`: **349 verified, 6 errors, exit 1** (three additional fixture/witness checks). Retaining the float type, dropping the stack prefix, not advancing PC, losing memory, suppressing a NaN conversion trap and accepting wrong source width were rejected.

All 26 intentional false postconditions were precisely rejected with no unrelated diagnostics. Exact hashes, commands and results are recorded in `wasm_float_numeric_evidence.json`. Prior source modules are unchanged; their independent negative receipts remain historical evidence. Timeout, unknown, source compilation failure or unrelated assertion failure cannot satisfy a negative test.

This is a pure independent source semantics cut. It is **not** a proof of the native float implementation, actual compiler/lowering, rounded add/sub/mul/div/sqrt/integral rounding, integer-to-float or width-changing floating conversions, full mixed-type activation or resource/metering refinement. Normal Cargo dependencies, compiler, and runtime remain unmodified.
