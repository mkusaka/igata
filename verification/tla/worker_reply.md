# Verified projection of actual worker reply field fragments

This cut connects two exact executable field-operation fragments to the verified [one-request worker protocol](worker_protocol.md). In the actual worker source, `Reply::complete` acquires its state lock, assigns the result, takes the waker, releases the lock, notifies, and optionally wakes it. `CallFuture::wait` and `CallFuture::poll` both try to take the result while their state guard is held. The runner verifies the committed source bytes and expected complete/notify source ordering, then extracts exactly:
- the two statements `state.result = Some(value); state.waker.take()`;
- the expression `state.result.take()`, occurring once in each consumer path.

The proof-only `ReplyState` projection uses opaque u64 identity/value tokens in place of native `Response` and `Waker` payloads. It relates the presence of a result to Published (not yet Consumed), and presence of a waker to the abstract registered flag. Under the explicit precondition that the state corresponds to a valid abstract phase, the two verified actual field fragments preserve this projection:
- Publication from Settled stores precisely the provided response token, clears the registered waker, returns the old waker token, and matches the abstract Publish action (including the captured-wake marker).
- Consumption from Published with a live consumer returns precisely the old result token, clears it, leaves the waker field unchanged, and matches the abstract Consume action.

The caller-phase/ownership preconditions are **not** themselves proved of actual worker code. The proof uses the bundled Vstd contract for Option::take. The actual Option::replace in poll registration was attempted but is not supported by the pinned Verus; no unproved assumption or substitute is inserted. Lock ownership/linearization, external native Response/Waker identities and effects, cancellation visibility, Request::answered single-publication invariant, native wait/notify progress, and actual end-to-end runtime refinement remain open. The source-order shape check does not prove native interleavings.

## Verification evidence

`worker_reply_initial_evidence.json` records source pin `e74ca58087b5dff139d1a8915709b15fed8e4d94e13c2eb4f6950b3a314ee8e8`, exact worker/runtime source hashes, independently verified worker model hash and extracted field fragments. Official Verus-TLA pin `ff97d67bd2dd1e3f277dbf182d4c907aa7b0eee8`, Verus 0.2026.12.27.fb52791, Rust 1.100.1:

- Positive: **155 verified, 0 errors, exit 0** = 145 upstream + 8 abstract Igata protocol + 2 actual projected field fragment obligations.
- Three deliberate mutations of extracted executable fragments: storing None rather than Some, returning captured waker without taking it, returning result without consuming it. Each: **154 verified, 1 error, exit 1**, exactly the relevant projection postcondition rejected. No timeout/unsupported syntax/compiler failure is accepted as negative success.

Reproduce in isolated proof-only output:

```sh
python3 verification/tla/verify_worker_reply.py --verus /path/to/verus --out /fresh/path/reply-proof
```

The runner verifies the exact upstream modules, checks the worker model hash against its initial receipt, pins actual source bytes, and validates distinct positive/negative overlays. All ordinary compiler/runtime source code, Cargo dependencies and emitted artifact behavior are unchanged.

## Accepted-runtime pin revalidation

On the accepted exact compiler checkout `b4c91aa3ed5167098ca30b1dc0b893f48421bb6cd5e5d0f8f12b20b82b41048d`, the new runtime file hash is reviewed and the worker.in full file plus mined tick and cancellation-token setter remain byte-identical (see the [worker mapping revalidation](worker_protocol.md)). The pinned upstream and model are unchanged. The actual two-fragment positive proof was rerun: **155 verified/0 errors, exit 0**. All three unchanged mutated executable overlays were rerun and rejected only on their expected projection postconditions (**154/1 each, exit 1**). Current receipt for this runtime is `worker_reply_runtime_b4c91aa_evidence.json`; the initial proof receipt remains historical. This revalidates the same projected field-operation cut and does not claim additional native runtime behavior.
