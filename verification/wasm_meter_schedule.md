# Fuel and interrupt checkpoints around verified local rewrites

[The schedule kernel](wasm_meter_schedule.rs) models a non-batched straight-line block whose first slot is an original entry and whose other slots are not entries. The charge is **derived by counting live charged positions**, not by counting observable effects: replacing a live instruction with a no-op does not make its position free. Source and target must certify identical original-start and live flags, and see the same sampled cancel/deadline flags at each checkpoint. The [lowerer](../src/lower.rs) and [runtime](../src/runtime.rs) source identities and relevant line ranges are recorded in the [receipt](wasm_meter_schedule_evidence.json); these sources are not themselves Verus-verified here.

For any finite sequence of certified blocks and any initial fuel, the before-effect checkpoint runs first. Cancellation precedes deadline, which precedes insufficient fuel. Failure preserves the current store and remaining fuel; success debits the block and runs its independent Wasm steps. The selected local windows do not trap when the antecedents hold. The proof gives the observed frame/store and exact fuel on success, or the exact reason, pre-effect store and residual fuel at the first rejected checkpoint. It does **not** assume all checkpoints passed.

* [Set/get and overwritten stores](wasm_store_window_meter.rs): from instruction shapes, typing and matching indices, the previously verified two-step proof discharges both block endpoints. All four adjacent store variants are eligible. A nonempty example covers all initial fuel values and sampled interrupts.
* [Versioned-copy sequences](wasm_copy_sequence_meter.rs): structural copy certificates discharge the endpoints of an arbitrary number of eligible pairs per live block. A six-opcode sequence with a redirection, elision and barrier is included.
* [False claims](wasm_meter_schedule_negative.rs): discount a live no-op, charge two blocks upfront, move an interrupt, mutate a global before cancellation, or put deadline ahead of cancellation. A real source-level global-write transition distinguishes a stale from a prematurely updated store.

This is a conditional interpretation of a provided original slot layout and observed interrupt trace, **not** proof that the actual region planner computes such a layout, the native runtime samples wall time or atomic flags identically, or arbitrary CFGs, batching, call/return checkpoints, exceptions and host effects refine this schedule. The old native guest and the normal Cargo graph are unchanged.

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 wasm_store_window_meter.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 wasm_copy_sequence_meter.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 wasm_meter_schedule_negative.rs
```

Pinned actual results: local-store graph 188 verified / 0 errors; versioned-copy graph 197 / 0; five deliberately incorrect clients 188 / 5 at their intended postconditions with no other errors. Shared interpreter and kernel obligations are rechecked, not counted as distinct coverage.
