# Optimizer pending expression proof cuts

The actual `src/lower/expressions.rs` defers single-use scalar expressions. Its `take` pops a pending top or reads a materialized slot, `flush` drains entries in order, and `LocalSet` / `LocalTee` take a term, flush older pending expressions, and write the local. This file distinguishes independently proven ordering conditions from actual executable fragment verification.

## Independent pure-term and snapshot theorem

`optimizer_pending.rs` defines a mathematical pure term as a set of read slots and a total mathematical evaluation function. Its soundness condition requires all declared reads to be in range and that agreement on those reads entails equal evaluation. This property is proved for materialized slot, low-word slot, literal, and the composition of two sound terms by an arbitrary mathematical total binary function. This is not evidence that the actual compiler renders the correct expression, or that an arbitrary source operation is total or free of effects. The actual selection/effect proof still has to establish that premise.

A sound pending sequence has in-range increasing destination slots and sound pure terms, with no later pending term reading an earlier pending destination. For any such sequence and arbitrary initial slot contents, `lemma_flush_snapshot` proves that sequential ordered materialization:
- has the same length as the initial slots;
- writes each destination to the term value from the common pre-flush snapshot;
- preserves every other slot.

For the actual ordering motivation in LocalSet/LocalTee, `lemma_flush_then_local_write` establishes that flushing older terms and then writing a local preserves their earlier snapshot values, and assigns the right-side value from that same snapshot, **provided** the local is not a pending destination and the removed right-side term does not read any older pending destination. A small local.tee alias example proves that materializing its pending local read before a subsequent local write preserves the former version in the result slot, for arbitrary old/new raw bits.

Reproduce:

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 verification/optimizer_pending.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 verification/optimizer_pending_negative.rs
```

Actual pinned Verus 0.2026.12.27.fb52791 / Rust 1.100.1 result: **9 verified, 0 errors**, exit 0. Four deliberate false properties (admitting a pending read after overwrite, overwriting the local before flushing its old alias, assuming equal slot index across different snapshots implies equal value, and dropping a binary operand's read dependency) each fail the named postcondition: **9 verified, 4 errors**, exit 1, no unrelated errors. The local measured receipt is `optimizer_pending_initial_evidence.json`.

## Exact executable Expressions::take (projected proof)

`verify_optimizer_take.py` reads the exact committed optimizer source and requires the recognized Value/Expressions shape and unique body. The actual body is inserted verbatim into `optimizer_take_template.rs`, **including the original debug_assert_eq!(slot, i)**. The executable Value shapes, Vec pending entries, and ops field are projected; text-expression payloads are opaque u64 tokens, not native String/content/evaluation/ownership proofs.

Under the explicit old-pending-top precondition (empty or top destination equals requested slot), the actual body returns the last pending value and removes exactly that entry, or, when empty, returns the requested materialized Slot without changing the pending entries. Ops is unchanged. This uses Verus/Vstd's Vec contracts. It does not prove the caller's real stack-height or version/read dependency invariant, nor that the projected values correspond to actual rendered Rust.

`optimizer_take_initial_evidence.json` pins source commit `3fb01a1524518458c8d7538550d46e7172a9106708758d726c6440966e52b580` and actual body SHA-256 `644b4d98fa06e575731c4e6575022b14e1ec27bebf034b27abad43f6fdb9b025`. Actual Verus results: **1 verified, 0 errors**, exit 0. Three altered executable fragments (empty fallback wrong index, discarding the pending value in favor of a slot, not popping pending at all) each reject the intended projection postcondition: **0 verified, 1 error**, exit 1. All are actual checker runs, not compilation failures.

```sh
python3 verification/verify_optimizer_take.py --verus /path/to/verus --out /fresh/path/optimizer-take
```

## Still not proven

The generic pending theorem is conditional on the dependency/ordered-destination/purity premises, and the exact projected take proof assumes the pending-top index. Establishing these from every real Expressions::emit call site, local version changes, materialized register lifetimes, correct Value/Term rendering, all trapping operations and effect/host/call/CFG barriers remains open. The native compiler's actual Vec/string allocation/ownership failures, general source-to-emitted refinement and metering equivalence remain distinct obligations. No normal Cargo dependency or compiler/runtime change is introduced.
