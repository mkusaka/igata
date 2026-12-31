# Resolved typed-ref / mixed memory prefix-suffix composition

This proof-only extension imports the already verified finite resolved source
chain unchanged. For arbitrary finite left/right instruction sequences and
initial state, concatenation equals continuation after the left result:
success runs the right sequence from the exact intermediate state; a left
memory trap, reference trap, or invalid step returns identically without
running the suffix. Rebasing shifts only the failure index, not its before-state,
kind, Store or heap. A right-local failure therefore has global index
`start + left.len() + local_index`; executing the exact preceding combined
prefix succeeds to that same before-state. Previous writes are not rolled back.

The concrete admitted trace writes 16 bytes and then traps on a resolved
nullable-to-nonnullable reference cast. Changing the start index or appending
a suffix cannot erase the failure or the earlier write. The seven negative
contracts reject wrong local/global index, rollback, resumed suffix,
failure movement, before-state mutation, and incorrect completed prefix.

Pinned Verus: 236 verified, 0 errors (230 inherited + 6 additional).
Negative: 236 verified, 7 exact named postconditions rejected, exit 1.
Initial path/macro parser failures and initial wrapper footer classification
are retained in the evidence; the final raw output was independently checked
without rerunning the solver. Only the matching terminal exact-count abort
footer is distinct from the seven semantic diagnostics.

This is independent finite source mathematics with resolved heap/reference
identity premises, not arbitrary Wasm validation, CFG extraction, actual
compiler/lowering/optimizer preservation, native Instance/ref allocation,
resource metering, or full runtime refinement. No ordinary Cargo dependency.
