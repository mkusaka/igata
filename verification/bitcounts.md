# Actual integer bit-count dispatchers

This proof cut covers `i32.clz`, `i32.ctz`, `i32.popcnt`, `i64.clz`,
`i64.ctz`, and `i64.popcnt` on arbitrary raw `u64` ABI operands. The
fixture is generated, compiled by Igata, and tied to the complete actual
export table, function table, typed wrappers, and six emitted dispatchers.
No executable statement is replaced by a shadow implementation. The runner
inserts contracts, loop invariants, and ghost-only bridge proofs, checks
that removing the annotations reproduces the actual emitted body, and
checks the ordinary generated file digests again after verification.

The independent Wasm source semantics count bits recursively over the
source width. The pinned Verus 0.2026.12.27.fb52791 standard library models
Rust's `leading_zeros`, `trailing_zeros`, and `count_ones` by its documented
intrinsic specifications. `bitcount_bridge.rs.in` proves the leading and
trailing scans' first-set-bit uniqueness and population-count recursion,
then relates each native intrinsic specification to the independent source
count. The trusted vstd intrinsic boundary is explicit; no local `assume`,
external-body shortcut, or timeout is counted as verification.

For the deterministic extracted fuel tail, each actual dispatcher handles
fuel below 2 without charging or modifying operand slots, fuel exactly 2
with the intermediate slot write and end-charge failure, and fuel above 2
with successful return after three charges. The high-slot frame and modeled
memory/global store are preserved. The real native cancellation/deadline
polling, runtime initialization and full host/link/refinement are separate
unproved obligations.

Observed local evidence (exact compiler and generated/source hashes in
`bitcount_initial_evidence.json`): six positive dispatcher overlays each
31 verified / 0 errors, and each deliberately wrong result and wrong fuel
variant exactly 30 verified / 1 intended error. Common supporting functions
repeat across the six overlays; these are not 186 unique theorems. Ordinary
locked offline Cargo then exercised 9,720 cases (135 bit-pattern values,
six fuel values, raw and typed APIs, six operations) with an independent
bit-by-bit oracle and whole modeled memory / globals / high globals checks.
The ordinary dependency graph contains only the consumer and actual guest.

The source is separate from ordinary Cargo. Re-run `verify_bitcounts.py`
with the already verified `verify_typed_control.py` source-export artifact,
pinned Verus and an actual Igata binary, then `check_ordinary_bitcounts.py`
on the same output. A proof report is not evidence of a general input
validator or end-to-end compiler correctness.
