# F06 supplement: Kani and Loom named capability scope

**Public source audit only; zero new actual proof or runtime results.**
This supplements the [additional-methods coverage delta](non-verus-formal-method-coverage-delta-2027-01-02.md)
and [formal-verification ledger](../formal-verification.md). The historical
scoped receipts and their counts remain unchanged and non-additive.
The current application evidence is from the public Igata ledger,
not new execution or inspection of held implementation models.

## Pinned official references

The existing tools are [Kani 0.69.0](https://github.com/model-checking/kani/tree/kani-0.69.0)
and [Loom 0.7.3](https://github.com/tokio-rs/loom/tree/v0.7.3).
These are complete source-document identities read at their respective tags;
the table is a reference inventory, not a verifier result.

| Pinned official file | Bytes | SHA-256 |
| --- | ---: | --- |
| [Kani `docs/src/SUMMARY.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/SUMMARY.md) | 2654 | `cc0d636fa137eafc9b9e80c20ad96ee5c8c8b681029ba086916e307c02313f5d` |
| [Kani `docs/src/reference/attributes.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/reference/attributes.md) | 10131 | `1e6c5d307f4d48338fa1c299fb625f2de1d0c879ec53601cd9a15f80280827e6` |
| [Kani `docs/src/reference/arbitrary.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/reference/arbitrary.md) | 3642 | `bcc7459a5ec31c1bba815eea62997c9541ac40fcb52cdc3375c9aaf643628439` |
| [Kani `docs/src/reference/bounded_arbitrary.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/reference/bounded_arbitrary.md) | 3036 | `708b1ec57d13d2916928ba1db65881c7148be752b7942e9c9f7017ff5692beac` |
| [Kani `docs/src/tutorial-loop-unwinding.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/tutorial-loop-unwinding.md) | 7266 | `78fb8821e84a9243e740a99decbb652eb29dd6a091c4c8a739c4cc26b4f884d6` |
| [Kani `docs/src/soundness.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/soundness.md) | 6732 | `63305d944b4b52629a832dbf4e6f1373eb9e434701f8f32daadc8f23eb3cb364` |
| [Kani `docs/src/rust-feature-support.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/rust-feature-support.md) | 9845 | `bc6b85c36affb50a7b1cfdb7703b77e8c424157e037d341d3dbb84d9deea0db6` |
| [Kani `docs/src/verification-results.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/verification-results.md) | 7426 | `d70518b489b5cf2a32945f99ad61cad643fbf7d8d40898d8094fc85a029e4b70` |
| [Kani `docs/src/reference/list.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/reference/list.md) | 4179 | `7072ae2c31563a9ea6bf78c43cc67e2f3cf4434b6a9277d034a822c92d8203fa` |
| [Kani `docs/src/reference/experimental/autoharness.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/reference/experimental/autoharness.md) | 64956 | `ba563e5c0f18d7d7db552a049fbad328097b86fbbc787d8658f3fcbc31a6dfb5` |
| [Kani `docs/src/reference/experimental/coverage.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/reference/experimental/coverage.md) | 1150 | `51c9fbd7ab2e41feb8f566f9341f7d635da76ef37a16b80cc6e6061104472194` |
| [Kani `docs/src/reference/experimental/contracts.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/reference/experimental/contracts.md) | 18629 | `70520b7c443360bf4de8cdf2bb4b2ead164e15a49ab146d9596fbac3f729babf` |
| [Kani `docs/src/reference/experimental/loop-contracts.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/reference/experimental/loop-contracts.md) | 30559 | `53a7beebc3b6bef30f22b388aa6c274c6abfa3c56fcd7d8ebb1fe022131c9e1a` |
| [Kani `docs/src/reference/experimental/stubbing.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/reference/experimental/stubbing.md) | 14444 | `e92c6cf8385ccada4bd133a614737f965561c93bd566cb876fd21a4e2788cd78` |
| [Kani `docs/src/reference/experimental/concrete-playback.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/reference/experimental/concrete-playback.md) | 3920 | `d2504f9820fb1edad1d6bda01f86d6cb7766c9561f442df6a1f4d6296f10440c` |
| [Kani `docs/src/reference/experimental/quantifiers.md`](https://github.com/model-checking/kani/blob/kani-0.69.0/docs/src/reference/experimental/quantifiers.md) | 5140 | `89f6ce42ac0d58b4c25e41e67020fb97df14c82decab09ded9ff0e2b4b61994d` |
| [Loom `README.md`](https://github.com/tokio-rs/loom/blob/v0.7.3/README.md) | 3018 | `1c0d0db3f1332c7a9591928d618b5ab35a7196f641c6da966b78753377e64a74` |
| [Loom `src/lib.rs`](https://github.com/tokio-rs/loom/blob/v0.7.3/src/lib.rs) | 20484 | `822212ca4f05a4e205c28f7692d3b07313b1d07f5985f6b5b6dad858bc2be227` |
| [Loom `src/model.rs`](https://github.com/tokio-rs/loom/blob/v0.7.3/src/model.rs) | 8529 | `035840da0ada949d4457032a8437eb1e1d21616e88e81ceee0b36d47e6961593` |
| [Loom `src/sync/mod.rs`](https://github.com/tokio-rs/loom/blob/v0.7.3/src/sync/mod.rs) | 457 | `7df5735b9dc3226858a1323b1303183eb9a5ac49a7a6fc10fa1f3593b4055720` |
| [Loom `src/sync/atomic/mod.rs`](https://github.com/tokio-rs/loom/blob/v0.7.3/src/sync/atomic/mod.rs) | 1002 | `78309ccd5e3f8b7841aef57d174d066ec1a7c09475ef92a2e9e566e3ca091499` |
| [Loom `src/thread.rs`](https://github.com/tokio-rs/loom/blob/v0.7.3/src/thread.rs) | 8811 | `c185afcb06046850d7a58b40f216a87764c7703a9b9dbfa56172635733eb32e0` |
| [Loom `src/future/mod.rs`](https://github.com/tokio-rs/loom/blob/v0.7.3/src/future/mod.rs) | 2026 | `42ea3d031e1b02b41bbb803b5488a473101cf7ffbc534397a78280733e8bcb7c` |
| [Loom `src/cell/mod.rs`](https://github.com/tokio-rs/loom/blob/v0.7.3/src/cell/mod.rs) | 183 | `9893c5866400bb76c580130d729c4ab91336998b9d570cb3582d62b6d0cd3c72` |
| [Loom `src/sync/barrier.rs`](https://github.com/tokio-rs/loom/blob/v0.7.3/src/sync/barrier.rs) | 711 | `caf04fe5729973e6a6546a88ea27d6fa698c3a26215c45831ffafb1473ce63da` |
| [Loom `src/sync/mpsc.rs`](https://github.com/tokio-rs/loom/blob/v0.7.3/src/sync/mpsc.rs) | 2679 | `8860d21bd848c57b5ae45debc7dadae2a89209996bd6d9a98f25aab7fe64f73d` |
| [Loom `src/sync/condvar.rs`](https://github.com/tokio-rs/loom/blob/v0.7.3/src/sync/condvar.rs) | 2141 | `88ef009fdbfe7aa25c13229378aa21cb471ac6a8365d59072734914a06d9f8f0` |

## Kani: observed and open capabilities

- **Scoped actual, existing ledger:** manual symbolic proof harnesses for
  exact selected generated/native fragments; finite operand, frame and
  memory domains; explicit unwinding with safety assertions retained;
  positive property results, named reachability covers and intended wrong
  outcome assertions. Kani 0.69.0 / CBMC 6.11.0 is the recorded pin.
  Not complete arbitrary Wasm/Runtime or general allocator verification;
  failed setup, insufficient unwind, undetermined properties, skipped
  controls and unrelated failures remain non-passes. A passing bounded
  cover/result is not an unrestricted theorem.
- **Related but exact API use unconfirmed:** `Arbitrary` derivation/manual
  implementation, experimental bounded arbitrary container values, named
  solver selection, panic expectation, list/metadata discovery, source
  coverage as distinct from reachability covers, auto-generated harnesses,
  concrete playback of a failing input and output format features.
  These documented capabilities need an actual admitted obligation and its
  own evidence before any coverage credit; not all are relevant to every
  proof. The pinned `should_panic` attribute cannot identify a
  particular expected panic, so it cannot replace the strict named
  negative-outcome gates.
- **Applicable-open experimental contracts:** function
  `requires`/`ensures`, write-modifies and panic contracts,
  `proof_for_contract` and `stub_verified`; loop invariants, modifies,
  decreases/termination, historic values and iterator index; universal/
  existential range quantifiers; and ordinary source stubbing.
  The verified Verus source/contract results do not establish Kani
  contract coverage. A manually supplied stub is another model
  assumption, not a proof of the body it replaces. Existing explicit
  bounded loop checks do not establish loop-invariant or termination
  tactics. Loop invariants alone need not prove termination.
  The pinned quantifier notes require constant bounds in the
  default SAT backend and treat a dropped symbolic quantifier
  as verification failure; unsupported encoding is not a pass.
- **Safety and TCB:** pinned soundness notes document default checks
  for arithmetic/shift overflow, divide-by-zero, bounds/pointer
  dereferences, panic, nonfinite float-to-int and leaks; enabled
  checks are not evidence of reaching every property class. Valid
  value invariants and uninitialized memory checks are unstable opt-ins
  whose concrete use has not been separately attested here.
  CBMC's fixed object-bit limit (default 16) bounds its object
  representation; a small modeled memory byte array is not a
  justification for arbitrary object counts. All unwinding assertions
  must pass. Standard-library model replacements and backend correctness
  are trust boundaries. The pinned notes identify known false-negative
  risk in restrictive virtual-dispatch analysis. Do not weaken the
  proof gate or treat unsupported/undetermined output as verified.
- **Out of model scope:** the pinned feature-support document states
  concurrent code is compiled as sequential; Kani does not check data
  races, Rust reference-lifetime/aliasing rules in general, or native ABI
  correctness. Bounded sequential checks are not a concurrency or
  all-undefined-behavior theorem.

## Loom: observed and open capabilities

- **Scoped actual, existing ledger:** the isolated mapped
  `Shared::notify` schedule cut, pre-registered waiter, same-lock
  model, two named positive model tests and one intended count-mismatch
  rejection. The model is bounded to three threads and 1,000 branches
  per permutation, with no permutation-count, preemption, duration
  or checkpoint truncation in that recorded cut. It does not establish
  arbitrary wake registration, native mutex or scheduler refinement.
  The separately prepared Reply model has no accepted positive or
  intended negative execution; retain its existing non-pass status.
- **Related API families not individually attested by that receipt:**
  models and Builder orchestration, atomic booleans/integers/pointers,
  explicit memory ordering and fences, other locks (RwLock),
  supported channel/Notify behavior, Cell/UnsafeCell, thread
  park/unpark and thread-local state, and optional future support
  (AtomicWaker/block_on, feature gated).
  These are public APIs, not automatic use or proof of their native
  counterparts. Scope them to a named workload only if the relevant
  interaction is mapped. Distinguish exported but unsupported APIs:
  `Barrier` is an upstream compile-only stub (both `new` and
  `wait` are unimplemented); `mpsc::Receiver::recv_timeout` is also
  unimplemented. `Condvar::wait_timeout` ignores its duration,
  performs a wait and reports no timeout. None is usable evidence
  of real timeout or barrier behavior in this pin.
- **Exploration controls:** Builder exposes max threads/branches,
  permutations/duration/preemption limits, checkpoint progress,
  explicit exploration, locations and log controls. A deliberately
  truncated or interrupted check is not an exhaustive result. Preserve
  any stricter recorded limits and complete outcome gate; tooling
  capability is not an authorization to rerun or to replace failed
  setup with another route.
- **Model limits:** the official pinned README states that SeqCst
  accesses are modeled with weaker ordering (SeqCst fences supported)
  and that some possible load-buffering executions are omitted.
  This can yield false alarms or missed bugs. Only replacement
  types/intercepted operations participate in the permutation model;
  unmapped native synchronization, I/O, clock, scheduler, real
  wakers and host progress are outside that evidence. Even successful
  exhaustive exploration of the chosen abstraction is not a proof
  of all C11 executions or arbitrary native schedules.

Kani bounded sequential, Loom bounded concurrent, Verus-TLA temporal
and Verus deductive evidence remain separate despite overlap.
No new proof credit, activation, source change, dependency installation,
command execution or retry follows from this census.
