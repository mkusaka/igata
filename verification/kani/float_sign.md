# Actual native float sign operators (prepared)

The actual generated module contains f32/f64 abs, neg and copysign.
All six actual dispatchers and their typed native wrapper/FUNC
bindings are exact. The Kani candidate copies the complete actual
dispatcher and the native unary or binary setup, exact selected match
arm and fallback. It verifies the fixed opcode and that every
omitted match selector is disjoint, including guarded selectors. No
native executable expression in the selected projection is rewritten.

The independent reference is a bit-mask model of sign and magnitude,
with low-32-bit normalization for f32. The symbolic harness is intended
to quantify every raw u64 operand and deterministic fuel input, scratch
and bounded unrelated modeled state. Every actual sign manipulation
must preserve NaN payload and magnitude bits per the source-level
FloatBits semantics. Six covers distinguish the fuel states, both sign
bits, and NaN values; copysign adds a seventh opposite-sign cover.
Three controls corrupt the sign bit, payload bit or charged fuel; each
must fail exactly the named outcome assertion while retaining the
unrelated-state assertion and all expected covers.

Pinned Verus native-arm support probes were actually run for all six
selected projections. All exited 1 without a verified result:
f32/f64 from_bits/to_bits and abs/copysign lack usable verifier support,
and unary negation of floating-point values is unsupported. Exact
diagnostics and raw hashes are retained. No assumed specification or
shadow implementation was added. These are explicit Verus gaps, not
negative proof controls or positive verification results.

Kani's official intrinsics documentation lists fabs and copysignf32/
copysignf64 as supported, motivating the separate bounded verification
attempt. That documentation is an applicability indication, not proof
that the pinned standalone solver handles this concrete artifact.
The symbolic Kani result remains **unexecuted** pending the actual
dedicated Hosted verification.

Ordinary local projection wiring in installed Rust 1.101.0 passed
8,640 finite positive cases across editions 2015 and 2024, plus 36
intended sign/payload/fuel mutant executions rejected for the exact
outcome label. Separately, the real ordinary generated module passed
8,640 raw and typed native calls, including positive and negative
zero, infinity, subnormal, signaling and quiet NaNs, payload bits,
and high raw f32 bits. Value, trap, fuel, memory and low/high globals
were checked. Locked offline Cargo dependency graph consists of only
the consumer and igata-guest, with exact unchanged ordinary artifacts.
The ordinary checker had harmless unused second-argument warnings
for unary-only test cases; all actual ordinary cases passed.

Reproduce local preparation and ordinary finite checks:

    python3 verification/kani/float_sign.py \
      --igata-bin <ordinary-compiler> --output <fresh-output> \
      --verus <pinned-verus> --compiler-source-revision <exact-sha>
    python3 verification/kani/check_ordinary_float_sign.py <fresh-output>

Dedicated symbolic verification uses the separate --run-kani flag
and one --op lane at a time. Do not treat partial, timeout, unsupported
intrinsic, or unrelated failure as proof. The runner records a strict
receipt after each case and accepts aggregate success only after all
four selected positive/negative variants pass their intended gates.
No runtime code changes are introduced. Native full-runtime polling,
cancellation/deadline, linking/Instance refinement, full compiler
correctness and other floating arithmetic remain separate obligations.

Primary references:
- https://doc.rust-lang.org/std/primitive.f32.html
- https://webassembly.github.io/spec/core/exec/numerics.html
- https://model-checking.github.io/kani/rust-feature-support/intrinsics.html

The dedicated Hosted replay subsequently completed all six operator lanes at ce0b81a2 (run 53006415877). See [actual per-case receipt](../float_sign_hosted_evidence.json): 2,034 positive property checks, 38 positive covers, 18 exact single-outcome mutation rejections, and 8,640 ordinary native cases. The bounded projection and original Verus unsupported scope are unchanged.
