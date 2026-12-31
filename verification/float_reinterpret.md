# Actual float bit reinterpretation

The actual-artifact checker generates a four-function Wasm module for
f32 to i32, i32 to f32, f64 to i64 and i64 to f64 reinterpretation.
It checks the complete emitted export, FUNC, dispatcher and typed
wrapper mapping. It inserts only ghost definitions, contracts and loop
invariants into the actual two-slot dispatcher and checks exact erasure
back to the ordinary emitted Rust body.

The independent FloatBits specification and its six nested state
modules are checked against their exact historical source SHA256
receipt and reverified/exported with pinned Verus 0.2026.12.27.fb52791.
The actual source export completed **307 verified, 0 errors**. Each
actual dispatcher then completed seven obligations: **28 verified,
zero errors** across all four. Eight intentionally wrong result/fuel
mutants failed exactly the intended invariant and one proof function.
Four altered export/FUNC/wrapper/dispatcher bindings were rejected
before proof processing. There is also an explicit wrong source-width
rejection theorem per operator, matching the independent type semantics.

The source relation is the actual FloatFrame transition for the
correctly typed operand, not merely equality of a reconstructed bit
expression. For arbitrary raw slots, 32-bit values normalize to the
low 32 bits and 64-bit values preserve all bits, including every NaN
payload, zero and infinity. The theorem models no source operation
when initial fuel fails, the performed operation in the scratch slot
when the terminal fuel tick fails, and the completed output/frame
when both ticks succeed. The model core memory/globals and all high
slots remain unchanged. The source FloatFrame extended state is
preserved by the transition; only its matching projected core state
is related to the actual runtime proof. Native polling, cancellation,
deadline, linker/Instance refinement remain open.

Separate locked offline ordinary Cargo execution checked **864 actual
native calls** (216 per operator) using raw and typed methods, signed
zero, subnormal/normal, infinity, signaling and quiet NaN payloads,
nonzero high raw bits for f32, and six fuel values. Exact result or trap,
fuel and memory/global/high-global state all passed; the dependency tree
remains only the ordinary consumer and the actual generated guest.
The ordinary files are hash-identical before and after execution.

Reproduce from the exact checked-in independent source receipt:

    python3 verification/verify_float_reinterpret.py \
      --igata-bin <ordinary-compiler> --verus <pinned-verus> \
      --output <fresh-output>
    python3 verification/check_ordinary_float_reinterpret.py <fresh-output>

The machine evidence file float_reinterpret_initial_evidence.json
records source/export, artifact, actual proof, mutation and ordinary
identity. The scope is not a compiler-wide proof; native floating
arithmetic and other floating operators have separate obligations.
