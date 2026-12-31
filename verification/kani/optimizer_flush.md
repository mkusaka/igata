# Exact projected optimizer flush: Kani prepared, not executed

The actual executable `Expressions::flush` body uses `Vec::drain(..)` in insertion order, calls `Value::assign(out, dst)?` for each item, and resets ops upon successful completion. The pinned Verus rejects both the Drain type and Vec::drain method as unsupported, so no unproved library specification or normalized substitute is installed. The existing independent pending-snapshot theorem proves what ordered materialization must preserve if its dependency premises hold; it does not prove that this actual loop/caller obeys those premises.

The separate Kani runner mechanically extracts the whole exact body (including its original comments and early return) from the pinned actual source. It uses a bounded projection of Value as an opaque token and Output as an assignment-call log with a deterministic injected failure. Thus the structural question is whether the actual loop calls assignment in insertion order, preserves a prior output prefix, drains all pending entries, resets ops on success, and retains the old ops count on error. It does **not** prove actual String output/formatting, Value evaluation, the actual pending bound, effects/barriers, or general compiler refinement. The Kani harness admits up to sixteen entries with arbitrary usize destinations, u64 tokens and ops; failure index and counts are symbolic, with five explicit covers (empty, ordered success, first/later failure, and nonzero ops reset).

## Local ordinary preparation

The initial receipt `optimizer_flush_initial_preparation.json` records the exact source/body/candidate hashes and Rust version.
- Positive extracted body: 918 finite ordinary cases, exit 0.
- Four mutated exact bodies (reverse drain, empty drain, omitted ops reset, ignoring the assignment error) compile and fail on the labeled ordinary check, exit 101 each.
- **Kani actual model-check status: NOT EXECUTED.** The local environment lacks the isolated Kani toolchain under current storage constraints. Finite ordinary smoke is not symbolic evidence and Verus' unsupported-syntax errors are not formal negative results.

```sh
python3 verification/kani/optimizer_flush.py --output /fresh/path/kani-optimizer-flush
# After pinned Kani 0.69.0 is installed through the existing isolated workflow:
python3 verification/kani/optimizer_flush.py --output /fresh/path/kani-optimizer-flush --run-kani
```

The second command verifies candidate digests, uses the existing strict Kani result inspector and requires all five covers and the exact positive/negative property outcomes. Missing, unknown, unrelated, or time-limited results do not count as success. It records `optimizer_flush_kani_evidence.json` only when all symbolic checks succeed. Ordinary compiler/runtime source and Cargo dependencies are unchanged; integration may choose a separate Hosted proof job if the aggregate Kani run exceeds its budget.
