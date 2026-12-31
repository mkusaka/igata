# Named typed integer division proof cut

`verify_typed_division.py` independently decodes a conservative binary Wasm
subset: one or more directly exported definitions, exactly two equal-width
integer parameters and a same-width result, no additional locals/instructions,
ordered `local.get 0; local.get 1`, a supported division opcode, and End.
Admitted operations are i32/i64 div_u, rem_u, and div_s. Signed remainder
is excluded from this Verus cut (separate bounded Kani evidence must not be
represented as full Verus coverage). Unsupported modules exit 2 before any
compiler or solver invocation; unknown emitted layouts exit 3 before solver.

The attachment checks the complete generated export/FUNC table, dedup aliases
from exact independent source types/body, typed export wrapper arguments and
result, actual dispatcher opcode and metering, and exact selected native
binary match arms. The existing fixed-op projection validates all matched
native selectors and retains the zero guard and signed checked overflow.
The verified prior independent source artifact is imported by hash, and the
exact dispatcher and source relation/fuel/store obligations are checked.
Annotations erase to the actual projected source/dispatcher. No shadow native
execution is substituted. Intentional wrong value, trap, fuel and signed
overflow controls must fail exactly one expected proof function. Preparation
must be byte-identical to actual proof candidates and ordinary generated files.

The first actual seven-export demonstration covers six distinct dispatchers
and one deduplicated alias, four unsigned positives (6 verified each) and two
signed division positives (16 verified each), plus 20 exact intended solver
negatives, seven rejected binding/native-selector corruptions, four decoder
tests, and an unsupported signed-remainder control. Ordinary Cargo-only
raw and typed exports check 12,096 result/fuel/frame cases using the exact
same generated Rust source, including divisor zero and signed overflow.
The graph is just the consumer plus generated guest; no verifier dependency
enters ordinary Rust. The proof source/runtime artifact, actual receipt, raw
log and ordinary lock identity are recorded in the evidence JSON. This does
not establish arbitrary Wasm compiler correctness, native Instance execution
refinement, host cancellation/deadline polling or unsupported opcodes.

Replay with the preceding verified typed-control source export:

```sh
python3 verify_typed_division_demo.py --igata-bin "$IGATA" \
  --source-proof "$OUT/typed-control" --verus "$VERUS" --output "$OUT/typed-division"
# Run using the ordinary Rust toolchain, not the isolated Verus toolchain.
python3 check_ordinary_typed_division.py "$OUT/typed-division"
```
