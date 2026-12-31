# Independent Wasm semantics (initial proof slice)

This file and `wasm_semantics.rs` are proof-only. The normal Igata crate does not import them and emitted guest crates require neither Verus nor any verifier-only dependency.

## Source of truth and model boundary

The `chain` export in `tests/optimizer.rs` contains nine raw body instructions, followed by the function's structural end:

`local.get 0; i32.const 0; i32.add; i32.const -1; i32.and; i32.const 1; i32.mul; i32.const 64; i32.rotl; end`.

The specification represents i32 and i64 as fixed-width unsigned bit patterns, a typed operand stack and typed locals, control-flow targets and a store of memory byte sequences and globals. Its checked small-step relation decodes operations in source order. Asm-level scratch registers, leaf dispatch, optimization choices and emitter text are absent. Modular integer arithmetic and the rotate-count mask express the original source semantics. Return, runtime trap, and invalid/unsupported source are distinct.

The implemented initial slice has local get, i32 constants and add/and/mul/rotate, unsigned division (including zero trap), validated-CFG branches with typed label arguments, and outer return. The chain theorem applies only to the identified straight-line function. It also states that all memory and global state is unchanged. The model does **not** yet implement loads/stores, global accesses or mutation, calls, structured-control-to-CFG validation, other arithmetic widths or proposals. Those operations and general transformation theorems remain separate obligations.

Resource fuel and external cancellation/deadline observations are not part of core WebAssembly semantics. The separate checkpoint relation requires cancellation before deadline before fuel checks, and preserves fuel on failed debit. The chain contract checks a nine-unit body phase followed by a separate one-unit end checkpoint. The mathematical step-unrolling bound of the source model is not execution fuel. Actual-runtime/host equivalence, observable interruption timing and the compiler's proof of CFG derivation remain separate obligations.

## Proof status

Verified with Verus `0.2026.12.27.fb52791` (commit `fb5279106582f89d3b3124a4650f55c31780443c`), Rust `1.100.1-x86_64-unknown-linux-gnu`, and the matching bundled Vstd and SMT solver:

- `verus --crate-type lib --num-threads 1 verification/wasm_semantics.rs`: **14 verified, 0 errors**, exit 0.
- `verus --crate-type lib --num-threads 1 verification/wasm_semantics_negative.rs`: deliberately wrong lowering, asserting that the original chain produces 8 from 7. The independent verifier rejected that exact postcondition: **14 verified, 1 error**, exit 1. The failure is neither a compile error nor a timeout.

The verified named lemmas cover the four source arithmetic identities, the nine-instruction chain and preserved arbitrary store, raw u64 slot decoding to i32, fuel-only chain observations, cancellation/deadline priority and interruption at End, typed branch stack transfer for an already validated label, and unsigned division by zero. They use the tool-provided logical semantics of integers, bit vectors and Vstd sequences. No new axiom, `assume`, or external-body assertion is used. Full CFG extraction, the semantics of unimplemented operations, the actual compiler rule-selection proof, all execution profiles and resource/host behavior remain unverified. A successful source chain theorem is not a general proof of the compiler and does not substitute for the separate actual-emitted-artifact proof.
