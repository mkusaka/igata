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

## Extended dependency, suffix, pop and local-write bridge

The second independent proof slice adds pure unary and select composition, retaining dependencies of both candidate terms and the condition. It proves that removing the last entry from any sound ordered pending sequence leaves a sound prefix and a sound right-side term with **no read of a prefix destination**. The derived property establishes rather than re-assumes the pending RHS read-disjointness premise for the abstract local-write theorem. The contiguous stack-suffix model derives that an abstract top destination is exactly height−1, preserves suffix shape across push/pop, and proves sound append given a sound term with increasing destination and read-disjointness. A local slot below the pending suffix has no conflict with deferred destinations. The actual emit call sites must still establish this layout, pure term mapping, and operand/effect premisses.

Rechecking the full independent pending model: **17 verified, 0 errors**, exit 0. All seven false properties rejected exactly (**17 verified, 7 errors**, exit 1): the four prior controls and a wrong top slot, missing select condition dependency, and retaining the removed destination after pop. Receipt `optimizer_pending_prefix_evidence.json` retains current file hashes; the earlier 9/4 receipt is historical.

`verify_optimizer_take_bridge.py` additionally verifies a wrapper around the **unchanged exact actual projected Expressions::take body**. The wrapper assumes the projected token pending vector matches the pure model and the contiguous suffix invariant holds. It derives the actual top-index precondition, calls the already verified body, and proves that the result corresponds to the previous top term (or materialized slot if empty), the new vector corresponds to the sound prefix and one-lower suffix, and the result is sound and reads no earlier pending destination. Unknown textual term tokens are mapped by an explicit opaque decoder parameter, not a proof of actual string contents. This connects the actual projected pop operation to the abstract local-write dependency cut; it does not prove the real caller establishes the model relation.

The combined local verification has **19 verified/0 errors, exit 0**: 17 independent pending obligations, the exact projected take, and this bridge wrapper. The same three deliberate actual-body mutations each reject exactly the take projection postcondition (**18 verified/1 error, exit 1**). Source and model/template hashes are recorded in `optimizer_take_bridge_initial_evidence.json`.

```sh
python3 verification/verify_optimizer_take_bridge.py --verus /path/to/verus --out /fresh/path/optimizer-take-bridge
```

## Exact projected emit append fragments

The actual `emit` branches for i32/i64 constants and narrow LocalGet contain these exact executable statements:
- `self.pending.push((h, Value::Bits(value as u32 as u64)))` for I32Const,
- `self.pending.push((h, Value::Bits(value as u64)))` for I64Const,
- `self.pending.push((h, Value::Slot(local_index as usize)));` for nonwide LocalGet.

The source runner requires the actual match-arm shapes, including the `!wide` guard, and extracts each statement without modification. Their projected Vec/Value-token proof establishes append of exactly the destination and raw bit/slot representation, preserving the prior vector and ops. The bridge lemmas use the established projected pending model, append literal/read terms, and prove the contiguous stack suffix grows by one and the result remains sound with true read dependencies. The LocalGet wrapper requires its validated local index to lie strictly below the pending suffix, deriving disjointness rather than assuming it per term. The constant wrappers have empty read sets. The surrounding `emit` dispatch, actual operator validity/tag/wide selection, possible prior flush, ops changes, and full caller maintaining the projection remain unproved.

Measured actual Verus 0.2026.12.27.fb52791 run with the existing pending/take bridge: **28 verified, 0 errors, exit 0** (19 prior model/take/bridge + 3 exact append fragments and 6 abstract/actual append bridge obligations). Deliberately mutated actual statements for i32 sign extension instead of low word, i64 narrowing, and LocalGet wrong index are each rejected on exactly the intended append postcondition (**27 verified, 1 error, exit 1**). The exact source, extracted fragments, proof templates and model hashes are pinned in `optimizer_emit_push_initial_evidence.json`.

```sh
python3 verification/verify_optimizer_emit_push.py --verus /path/to/verus --out /fresh/path/optimizer-emit-push
```

### Verification-count policy for shared pending model growth

The exact take bridge and emit-append runners include the current independent pending model. They require at least the independently established positive minima of 19 and 28 respectively. Each negative must still reject exactly the one intended postcondition, with verified count exactly the positive count minus one; no timeout, compile failure, or unrelated error is permitted. This prevents unrelated added model lemmas from invalidating a successful existing cut while preserving the original proof minima and strict mutation test. Actual reruns on the unchanged current model again returned 19/0 and three 18/1 negative results, and 28/0 and three 27/1 negative results, recorded in `optimizer_take_bridge_runner_revalidation.json` and `optimizer_emit_push_runner_revalidation.json`. The initial receipts remain unchanged.

## Actual flush control-flow check, preparation only

The exact `Expressions::flush` body contains native Vec::drain, which the pinned Verus cannot verify without an unproved library specification. No such assumption was added. The [bounded Kani projection preparation](kani/optimizer_flush.md) extracts the original loop exactly and checks the assignment-call order and error/reset control paths; its ordinary smoke passes, but the Kani model-check run is still **unexecuted**. This does not prove native String emission or effect/lifetime correspondence.

## Still not proven

The generic pending theorem is conditional on the dependency/ordered-destination/purity premises, and the exact projected take proof assumes the pending-top index. Establishing these from every real Expressions::emit call site, local version changes, materialized register lifetimes, correct Value/Term rendering, all trapping operations and effect/host/call/CFG barriers remains open. The native compiler's actual Vec/string allocation/ownership failures, general source-to-emitted refinement and metering equivalence remain distinct obligations. No normal Cargo dependency or compiler/runtime change is introduced.
