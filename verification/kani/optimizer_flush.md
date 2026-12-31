# Exact projected optimizer flush: bounded Kani proof pending

The actual executable `Expressions::flush` body uses `Vec::drain(..)` in insertion order, calls `Value::assign(out, dst)?` for each item, and resets ops upon successful completion. The pinned Verus rejects both the Drain type and Vec::drain method as unsupported, so no unproved library specification or normalized substitute is installed. The existing independent pending-snapshot theorem proves what ordered materialization must preserve if its dependency premises hold; it does not prove that this actual loop/caller obeys those premises.

The separate Kani runner mechanically extracts the whole exact body (including its original comments and early return) from the pinned actual source. It uses a bounded projection of Value as an opaque token and Output as an assignment-call log with a deterministic injected failure. Thus the structural question is whether the actual loop calls assignment in insertion order, preserves a prior output prefix, drains all pending entries, resets ops on success, and retains the old ops count on error. It does **not** prove actual String output/formatting, Value evaluation, the actual pending bound, effects/barriers, or general compiler refinement. The Kani harness admits up to sixteen entries with arbitrary usize destinations, u64 tokens and ops; failure index and counts are symbolic, with five explicit covers (empty, ordered success, first/later failure, and nonzero ops reset).

## Local ordinary preparation

The initial receipt `optimizer_flush_initial_preparation.json` records the exact source/body/candidate hashes and Rust version.
- Positive extracted body: 918 finite ordinary cases, exit 0.
- Four mutated exact bodies (reverse drain, empty drain, omitted ops reset, ignoring the assignment error) compile and fail on the labeled ordinary check, exit 101 each.
- **Local Kani actual model-check status: NOT EXECUTED.** The local environment lacks the isolated Kani toolchain under current storage constraints. Finite ordinary smoke is not symbolic evidence and Verus' unsupported-syntax errors are not formal negative results.

```sh
python3 verification/kani/optimizer_flush.py --output /fresh/path/kani-optimizer-flush
# After pinned Kani 0.69.0 is installed through the existing isolated workflow:
python3 verification/kani/optimizer_flush.py --output /fresh/path/kani-optimizer-flush --run-kani
```

The second command verifies candidate digests, uses the existing strict Kani result inspector and requires all five covers and the exact positive/negative property outcomes. Missing, unknown, unrelated, or time-limited results do not count as success. It records `optimizer_flush_kani_evidence.json` only when all symbolic checks succeed.

## Hosted interruption and independently staged retry

The prior [Hosted attempt](https://github.com/mkusaka/igata/actions/runs/52988122016/job/164063608573) reached the 918 ordinary cases and all four ordinary mutations. At 2026-12-31 15:14:47 UTC the runner shut down (exit 143) during the flush proof without a completed solver result. This is **not a symbolic positive proof, a negative rejection, or a counterexample**. The other proof families in the same job are separate; they do not establish flush.

The revised runner preserves the sixteen-entry generated candidate bytes, all five covers, all four mutations, and unwind 20 exactly. A separate four-entry projection provides a smaller explicitly partial symbolic theorem, never proof of the sixteen-entry bound. The local generation smoke verified each projection (90 and 918 ordinary cases respectively, four labeled ordinary mutation failures per projection), and five synthetic receipt-gate tests exercised separate case completion, bound mismatch, interruption/timeout, tampered prior logs, and unrelated negative failures. The latter tests use synthetic parser fixtures, **not Kani**, and neither projection has an actual verified symbolic receipt yet. Exact generation receipts and the first interruption are recorded in `optimizer_flush_split_preparation.json`.

For independent jobs, choose a fresh output per bound, then run all five real solver cases (or select one variant serially in the same repeated output):

```sh
python3 verification/kani/optimizer_flush.py --bound 4 --output /fresh/path/kani-flush-4
python3 verification/kani/optimizer_flush.py --bound 4 --output /fresh/path/kani-flush-4 --run-kani
python3 verification/kani/optimizer_flush.py --bound 16 --output /fresh/path/kani-flush-16
python3 verification/kani/optimizer_flush.py --bound 16 --output /fresh/path/kani-flush-16 --run-kani
# Optional per-case execution (serially within a bound):
python3 verification/kani/optimizer_flush.py --bound 16 --output /fresh/path/kani-flush-16 --run-kani --variant positive
```

Each case writes its raw log directly, a `started_not_verified` receipt before invoking the solver, and a checked per-case receipt immediately upon exact expected verification. Timed-out or incomplete cases remain unverified; the all-case mode proceeds with independent remaining cases, then fails if any are incomplete. The aggregate is written only after all five same-bound/generation/candidate/verifier receipts and corresponding raw logs pass the strict parser anew. An explicit mismatching bound, missing/unreachable target, failed or incomplete cover, wrong diagnostic, unrelated failure, or modified log is rejected. Bound4 and bound16 must be reported separately. Normal Cargo, runtime and compiler source are unchanged.
