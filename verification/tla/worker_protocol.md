# Temporal proof: one-request worker protocol

This is an isolated proof-only model for a single fresh admitted worker request. It uses the official [Verus-TLA library](https://github.com/anvil-verifier/verus-tla) pinned at `ff97d67bd2dd1e3f277dbf182d4c907aa7b0eee8` (package 0.1.2), verified against the same installed Verus/Vstd. No dependency or instrumentation enters the normal Igata compiler, generated guest, or Cargo manifest.

## Actual code mapping, not native refinement

The initial run pins the Igata compiler source commit `85044b62f06f3894508a491eeaf4e92100b045555d5fbd57aaee0adc7a36246d`. The runner verifies the files are exact committed bytes and match the reviewed model mapping hashes for [worker.in](https://github.com/mkusaka/igata/blob/85044b62f06f3894508a491eeaf4e92100b045555d5fbd57aaee0adc7a36246d/src/worker.in) and [runtime.rs](https://github.com/mkusaka/igata/blob/85044b62f06f3894508a491eeaf4e92100b045555d5fbd57aaee0adc7a36246d/src/runtime.rs). Any change in those files requires reviewing the mapping.

- Queued → initial tick → guest → final tick → settled follows the worker receiver's `tick(0).and_then(execute).and_then(tick(0))` path. A guest trap, failed checkpoint, or unanswered request dropped on shutdown/unwind can settle without success. The abstraction permits stutter, including unbounded blocking by an external host.
- The independent tick transition follows observed owner/request cancellation, then observed deadline expiry, then checked fuel subtraction. Observer outcomes are explicit inputs; the model does not prove relaxed atomic visibility, clock progress, immediate cancellation, or which actual code paths issue checkpoints. Fuel is modeled under the limited regime where it changes only through these debits.
- `CallFuture::poll` registers or replaces a waker while pending, otherwise consumes a published result. `wait` may stutter (including spurious wakeups), and its result consumption is the same abstract action. `Drop` requests cancellation and removes a not-yet-captured waker.
- `Reply::complete` publishes a result and takes a waker under the state lock, then notifies the condition variable, then optionally wakes the captured waker. The model separates those events, including consumption before notification. `Request::answered` and its Drop guard motivate the single publication action; their executable implementation/caller invariant is a separate refinement obligation.

Abstract state retains phase, fuel ledger, terminal outcome, last sampled tick, request-cancel flag, consumer liveness, waker and notification flags, and publication/consumption counts. It does not model the actual payload, native Mutex/Condvar/Arc/Waker mechanics, queue/multi-request FIFO or shutdown joins, thread or memory-model behavior, snapshot restoration, resource changes by hosts, or all runtime operations. Shared-memory `atomic_wait` / `Shared::notify` in threads.rs are a separate verification task, not this Reply notification proof.

## Safety (no fairness premise)

`worker_spec = Init /\ []Next` admits every behavior of the stated abstract transition relation. The official library's `init_invariant` rule establishes always-invariant from proved initialization and step preservation. For every admitted finite prefix of any behavior:

- fuel remains bounded by its initial budget with exact nonnegative spent+remaining ledger; failed checkpoints do not debit;
- sampled cancellation precedes sampled deadline, which precedes a fuel-exhaustion trap; successful debit is exact;
- publication and consumption counts are at most one; a consumer cannot consume before publication; terminal outcomes are stable and request cancellation is monotone;
- pending/completed notification implies prior publication; registered/captured wake state obeys the abstract phase and notification order.

The temporal action property also establishes fuel does not increase and publication/consumption/cancellation/notification markers cannot regress. These are abstract protocol theorems, not executable Rust refinement.

## Conditional liveness

The official `generalized_weak_fairness` premise says a continuously pending notification action is eventually scheduled. The official `wf1_variant` rule proves that a published pending notification leads to notification under that premise; it does not assume that a guest or callback returns, that a cancellation request is observed, or that a consumer or waker is eventually scheduled.

Non-vacuity/counterexample: the actual proof constructs a concrete valid execution Queued → Settled(Cancelled) → Published → stutter forever. Notification stays pending and never occurs, so unconditional eventual notification is not entailed. It also proves a concrete fair execution that performs Notify and then stutters. No fairness guarantee is imported for native scheduling.

## Actual verification results

The proof runner verifies the eight unchanged official Git source blobs and all **145 upstream** proof obligations first. It then verifies the model together with that exact upstream library using Verus 0.2026.12.27.fb52791 / Rust 1.100.1, `--crate-type lib --num-threads 1 --no-cheating --multiple-errors 10`:

- **Positive: 153 verified, 0 errors, exit 0** (145 upstream + **8 Igata protocol obligations**).
- **Negative: 153 verified, 6 errors, exit 1**. The intended false postconditions are cancellation priority, cancelled-tick debit, notify before publish, duplicate publication, consume before publication, and unconditional notification progress. All six exact named postconditions are rejected. No timeout, compile error or unrelated assertion/diagnostic is counted.
- The proof sources introduce no new `assume`, axiom, or external-body contract. TCB is the pinned verified upstream library, bundled Verus/Vstd/SMT and explicit mathematical abstract-state assumptions. The upstream verification is not counted as proof of Igata; no local/Hosted timing or concurrency tests substitute for refinement.

Run the isolated verifier with the current exact prerequisites:

```sh
python3 verification/tla/verify_worker.py --verus /path/to/verus --out /fresh/path/worker-tla
# Optional --upstream-source /path/to/exact/pinned/tree (no network).
```

The runner calls the existing upstream pin verifier, writes separate wrapper modules without altering the upstream files, checks the pinned actual mapping source hashes, verifies positive and negative model, and emits `worker_evidence.json`. `worker_initial_evidence.json` is the measured receipt for the initial verified slice; future changes need rerun and source mapping review.

## Revalidation for accepted fused-word helper source

The accepted compiler source revision `b4c91aa3ed5167098ca30b1dc0b893f48421bb6cd5e5d0f8f12b20b82b41048d` adds exactly 39 lines of dedicated fused-memory word helper definitions in runtime.rs (outside the mapped worker protocol). Comparison to the original source pin finds no other worker/runtime changes. The entire worker.in file is byte-identical; `Runtime::tick` (752 bytes, SHA-256 `3b3897c04cf066c15272cf05a58b91aa0ba76fbfdaed9d6579476ac1cbab56b4`) and `set_request_cancel` (170 bytes, SHA-256 `594e1362dd5e40a42987c303b3a986cdea4c358d8844cf9c8277ea27d0ba799e`) are exactly unchanged. The whole new runtime file SHA-256 is `0f1aa87d571052dab692ea539517a06426fa7fa2a3988b6dc2908b8a9bf31d40`.

The runner accepts only the reviewed original and new full-file hashes and additionally checks both exact mapped runtime fragment hashes. Rerunning on the committed accepted checkout with the official upstream pin returned 145 upstream + 8 Igata worker proof obligations (153/0, exit 0) and six targeted negative postcondition rejections (153/6, exit 1), preserving the original model and negative hashes. The current receipt for that runtime mapping is `worker_runtime_b4c91aa_evidence.json`; the initial receipt remains historical. This is source-mapping revalidation, not proof that the new memory helper or entire actual Runtime refines the worker model.

## Follow-up proof obligations, not completion claims

1. Partial follow-up verified in [worker_reply.md](worker_reply.md): exact critical-section publication and result-take fragments refine the abstract projected token state. Poll waker replacement, actual lock/waker ownership, request-answer invariant, and native implementation refinement remain open.
2. Connect actual `Runtime::tick` sampled branches to the model's pure observations and debit, without treating atomics and wall clock as proven. Existing generated deterministic fuel-tail proofs do not cover the sampled native prefix.
3. Model atomic wait registration, notify count/FIFO removal, cancellation/deadline precedence, lock identity, and conditional wake progress as a separate protocol. Multi-request queues, worker shutdown, and host arbitrary blocking remain open.
4. Independent integer bitcount/select/comparison and full/narrow integer memory source transition width/sign-extension/OOB-preservation proofs are recorded separately in [wasm_semantics.md](../wasm_semantics.md). Actual lowering/runtime correspondence for all source operations, non-integer memory/other source instructions and optimizer slot-version/effect state-machine refinement remain open.
