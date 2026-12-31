# Bounded actual integer-memory width verification (prepared)

The runner compiles one actual Wasm module with eleven integer memory
roundtrips (all i32 narrower loads, all i64 narrower loads, and full
i64 load/store). It checks the complete emitted export/dispatcher
inventory, exact typed wrapper and FUNC mapping, and generic checked
window width and load/store opcode for each case. Each positive Kani
candidate copies the exact emitted dispatcher and complete actual
generic native helper bodies (effective_address, checked_window,
load_from, store_to) plus the deterministic tick tail. The proof
harness is a bounded runtime projection rather than a native full
Instance.

The independent executable reference uses explicit little-endian
byte replacement, low-width masks, sign extension from the loaded
width, exact scratch state, and deterministic fuel/trap outcomes.
It covers every u32 address, arbitrary raw u64 value, fuel and
unrelated modeled state within a **16-byte memory** projection, with
a bounded dispatcher loop. The separate source-level Verus integer
memory model defines low_memory_word, load_le_width,
store_le_width, integer_load_value, and
lemma_wasm_integer_memory_roundtrip; this preparation is not a
cross-engine refinement theorem and does not replace that source
proof.

Six reachability covers are required: pre-operation exhausted fuel,
out-of-bounds access, terminal fuel failure after the write, completed
operation, and both loaded sign-bit cases on completion. Four negative
variants corrupt the written bit, signedness (or full-width loaded bit),
window length, or charged fuel. The strict per-variant runner checks
the named outcome and unrelated-state properties, all six covers, and
the exact intended rejection. Timeouts, missing properties, partial
results and unrelated failures remain unaccepted. Each case has a
separate receipt and raw-log hash; a shutdown cannot produce aggregate
success.

Local preparation with ordinary installed Rust 1.101.0 executed all
eleven cases in editions 2024 and 2015: **12,320 finite positive
wiring cases**, and 88 intended mutant executions (four per case per
edition). These are not symbolic Kani results. Kani 0.69.0 must
actually complete each selected case; no local Kani solver execution
is claimed. Keep the ordinary and symbolic receipts distinct.

Example dedicated Hosted case (one operator per matrix lane; variants
may be split if needed):

    python3 verification/kani/memory_widths.py \
      --igata-bin <ordinary-compiler> --output <fresh-case-output> \
      --compiler-source-revision <exact-compiler-source-commit> \
      --op i64_32s --run-kani

The ordinary source hashes and exact candidate/receipt details are
recorded in memory_widths_initial_preparation.json. The proof
infrastructure has no dependency on ordinary generated-crate builds.
Native runtime polling, cancellation/deadline, allocation/link/Instance
refinement, and an unbounded linear-memory native proof remain open.

## Separate real generated guest ordinary evidence

The same ordinary emitted module (including the original 64 KiB
memory declaration) also passed 14,784 native calls, 1,344 each for
all eleven operations. In addition to raw invoke calls, the normal
typed native export wrappers were exercised. Addresses include
interior and unaligned accesses, the last valid access, the first
out-of-bounds address and high u32 addresses. Values include low-width
sign boundaries and arbitrary high raw bits; the finite fuel set is
0, 4, 5, 6, 7 and 100. Each call checks exact result or trap, fuel
remaining, full memory byte contents and unchanged low/high globals.
The ordinary generated files match their preparation hashes before
and after execution. Cargo's locked offline dependency graph contains
only the consumer and igata-guest. This is separate from the earlier
bounded projection wiring smoke and **not** Kani solver evidence.

    python3 verification/kani/check_ordinary_memory_widths.py <fresh-case-output>

See memory_widths_ordinary_actual_evidence.json for the exact
ordinary receipt and generated input/output hash correspondence.
