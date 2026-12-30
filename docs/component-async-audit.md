# Async component execution audit

This audit tracks [the canonical ABI](https://github.com/WebAssembly/component-model/blob/main/design/mvp/CanonicalABI.md) and [binary grammar](https://github.com/WebAssembly/component-model/blob/main/design/mvp/Binary.md) against the pinned parser. The sources are active drafts. In particular, the thread sharedness byte and the GC option have different interpretations across revisions.

## Linking and validation

The linker captures validated core function types even for a canonical lower or intrinsic immediately lifted by the same component. It follows concrete heap type references through entire recursion groups, preserves sibling order, and emits those types after relocated module types. This keeps existing type indices stable. If a module already imports the same binding, that module supplies the signature. Each component scope retains its own validator arena.

The resource fixture exposes a direct lift of waitable-set.poll. The GC inference fixture lowers an imported option identity function and lifts it again with no intervening core module. It checks both arms of a three-type recursive group.

The binary reader first accepts a complete pinned canonical section. If that fails it tries explicit thread sharedness and then the bare draft GC option with both thread grammars. Decoding follows instruction boundaries. A legacy core type index equal to an opcode or option byte is still an index. When two encodings are syntactically indistinguishable the pinned grammar takes priority.

## Threads and capabilities

| Input | Execution | Tests |
| --- | --- | --- |
| thread.spawn-ref, thread.spawn-indirect with a private closure | Queue a cooperative closure on the current task. Its capture and register chain remain live across a switch. | agents, threads |
| Explicit shared spawn, legacy shared closure | A bounded native group accepts the closure when it has a free spawn slot. Each worker uses a separate runtime and no host capabilities. | agents |
| thread.available-parallelism | The first query fixes the reported width for the component instance, including queries made by workers. Subsequent calls can impose a smaller spawn budget. | agents |
| thread.new-indirect | Return a suspended cooperative closure. The table address width and the capture width are independently validated. | threads |

For text without a sharedness keyword, closure declarations and outer type aliases disambiguate legacy shared references. Private closures use private funcref tables. The current indirect-spawn prose requires a shared table while allowing a non-shared element type. Core shared tables reject those private references. The private case follows the table rules for thread.new-indirect pending clarification.

A task can park 4095 explicit cooperative threads. A parallel invocation includes the caller in its limit of 64. Slots limit total successful native spawns in a group, so a completed worker does not grant an unbounded sequence of new spawns. Native agents share declared shared core state. Component-owned handles, borrows, waitable sets and the host implementation remain local. Sharing a core reference does not grant a worker access to a resource table.

## Suspension and cancellation

- Validate a callback WAIT handle before returning Pending. A parked callback, stackful waiter or explicit guest thread prevents another invocation from dropping its set.
- A callback WAIT gives pending cancellation priority over ordinary ready events. Plain waitable-set operations continue to wait for their members. Direct synchronous channel copies remain blocked until the operation makes progress or the peer closes. An asynchronous copy can be cancelled through the endpoint protocol.
- A pending lower keeps the borrow alive until delivery of the terminal event. A terminal host poll trap or unsolicited cancellation has no remaining continuation. Cleanup removes membership, the subtask and its loan counts. The resource fixture tests successful revocation, terminal failure and unsolicited cancellation, then releases the original guest owner.
- The host owns its I/O. A synchronous host method already executing arbitrary blocking code must cooperate for cancellation to take effect.

The live-input, resource, borrow-scope, gc-queued and gc-mixed-stream guests cover resumable calls and ownership boundaries. See [GC representation details](component-gc-details.md) for channel slots and [measurements](component-gc-performance.md) for performance methodology.

## Migrating cancellation delivery

The default follows the [canonical ABI at 5a1a972](https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/design/mvp/CanonicalABI.md) and [text grammar](https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/design/mvp/Text.md). [Proposal change 716](https://github.com/WebAssembly/component-model/commit/8892da0f5587c4253bb82b9b06120b9a8eef2b26) removed the cancellable immediate on September 4, 2026. [wasm-tools change 2630](https://github.com/bytecodealliance/wasm-tools/commit/e2d3556ae7aec4acd26a0695c7905930db45753d) implemented that change. The [pinned 1.264.0 reader](https://github.com/bytecodealliance/wasm-tools/blob/9929c14cfcaf56a0024eb43f7e41495bcda14cbc/crates/wasmparser/src/readers/component/canonicals.rs) reserves the byte as zero. The parser tests reject the obsolete nonzero immediate in both wait and poll.

A request is distinct from delivery. A plain poll of an empty set returns NONE even with cancellation pending. A plain wait on an empty set stays suspended. An ordinary stream event can still complete the call. Calling task.cancel before delivery traps, as in the [upstream pending-cancellation test](https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/test/async/cancel-not-delivered.wast). A callback returning YIELD or WAIT can receive TASK_CANCELLED (6). The caller can also cancel a queued task before it begins.

For existing guests that expect event 6 from a stackful wait or poll, set `vm.set_legacy_wait_cancellation(true)` before starting the guest. This runtime extension applies across the instance's nested components. It keeps the current binary grammar. Calling `vm.set_legacy_wait_cancellation(false)` restores standard delivery. To migrate the guest, use an asynchronous callback and acknowledge event 6 there, or drive the original waitable to completion. An execution deadline or fuel limit can still interrupt a guest independently of this protocol.

## Direct asynchronous GC results

A packed lower returns a status and uses a result cell. A legacy typed GC lower can instead expose the result as core return slots. For a cooperative caller the direct form parks the register range until the host or nested component replies. Polling a pending host may change its private token. The root token stays stable. Nested guests can yield, park explicit threads, or wait behind backpressure. While the child cannot enter, the scheduler roots the original register arguments and delays borrow acquisition and ownership transfer.

The [direct polling fixture](../tests/fixtures/gc-direct-poll.in) covers tail calls with two 64-bit words, a suspended peer, malformed host results, sticky cancellation, nested string handoff across collection, and replay after a terminal host trap. The [resource fixture](../tests/fixtures/gc-object.in) checks three distinct owner lifetimes during a queued borrow. Cancellation before entry takes no loan. Dropping the owner before entry invalidates the stored argument. A started loan prevents another invocation from releasing the owner until the child has returned.

When a sibling traps, the scheduler unwinds the abandoned direct child's saved frames, stack reservations and pins. The cleanup follows only private child tokens and keeps independent suspended siblings alive. It runs iteratively without executing guest destructors on the native stack. Host implementations remain responsible for outstanding external operations if an instance traps.

A poll rejected before entering the guest keeps the public continuation available for retry. Once admission succeeds, an exhausted budget that traps the active task invalidates that token and releases its direct descendants. The tests cover both an already-started child and a queued child.

## Verification

Run the component, collector and parser tests with `cargo test --locked --features wit --lib --test component --test gc`. Generated guests execute the linked code in fresh packages. Validation-only tests reject mismatched closure sharedness, invalid capture types and extra results.

## Dispatch costs

The [paired run](https://github.com/mkusaka/igata/actions/runs/52742577332) compared the compiler at cfdb76bb with 7287a728. The generated guest used the speed profile and the Rust release build on one Instabox medium runner. Each process discarded five warm-ups and took the median of 31 exports, each performing 50,000 iterations. Both workloads checked the final context value after every timed call.

| Loop | Baseline medians (ns) | Candidate medians (ns) |
| --- | ---: | ---: |
| context.set | 1,040,210 and 1,060,200 | 869,100 and 855,540 |
| context.get followed by context.set | 2,051,240 and 2,035,250 | 1,891,610 and 1,905,270 |

An intrinsic that switches stacks needs its arguments to outlive the register borrow. At most four words fit in the new local array. Larger calls retain the owned-vector path. The write loop avoids 50,000 input vector allocations per invocation. Output vectors still cost allocations on reads. The mean of the two medians decreased by 17.9% for writes and 7.1% for increments in this run. These are local dispatch measurements.

Run `bash scripts/perf-component-gc.sh async` with `IGATA_BASE` and `IGATA_BIN` set to baseline and candidate executables. Both must enable components. Execution order is baseline, candidate, candidate, baseline.

## Linking repeated components

The linker records exported canonical imports awaiting type capture. Resolving a child now checks that child's functions against the pending set, avoiding a scan of all exports from earlier siblings. A [paired release compiler run](https://github.com/mkusaka/igata/actions/runs/52748324208) compared c993324d and 3c47fa90 on an Instabox medium runner. Each compiler generated Rust for the same source in a fresh directory. The driver verified identical Rust bytes, discarded the first sample and alternated process order for seven further runs. The reported time includes compiler startup, parsing, validation, linking and writing the guest package.

| Child instances | Baseline median (ms) | Indexed median (ms) |
| ---: | ---: | ---: |
| 64 | 2.142 | 2.047 |
| 512 | 10.264 | 6.594 |
| 2,048 | 82.051 | 22.697 |

To reproduce the comparison, build both revisions in release mode with components enabled. Set `IGATA_BASE` and `IGATA_BIN` to the two compiler executables and run `python3 scripts/perf-component-link.py` from a revision containing the script.

A subsequent change shares relocated recursion groups by validated definition. The group-count test creates 256 instances, retaining all 512 canonical bindings and only two function type groups. The direct-lifts fixture exercises independent waitable sets and GC list-of-string imports across two child instances and their parent. Sharing this metadata can change emitted type indices. The exact-byte check is for the indexed comparison above.

## Canonical adapter contexts

The [canonical ABI](https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/design/mvp/CanonicalABI.md) assigns storage to the implicit thread. Reallocation and local destruction run with fresh, zeroed slots. Post-return uses the original implicit thread's values. The scheduler restores the enclosing slots on return and on traps. The [adapter fixture](../tests/guests/adapter-context.wat) exercises both slots during start, allocation, destruction and post-return. It also checks the restricted import set during canonical calls, including resource representation access and rejected waitable creation.

## Polling sparse waitable sets

The first reverse index ordered waitable IDs within each set. The scheduler copied the members before polling because event delivery can change membership. For up to 16 total memberships the snapshot fit inline and the small table could be scanned directly. The [first indexed implementation](https://github.com/mkusaka/igata/actions/runs/52751538076) reduced the 4,096 unrelated member case from 5.49 ms to 71–74 µs per 1,024 polls, but added about 10% overhead with no unrelated members.

A [paired release run](https://github.com/mkusaka/igata/actions/runs/52752580373) compared 0b652f79 with 4f4e5e6c after adding the small-table path. The driver polled one idle member 1,024 times per sample and assigned unrelated members to a second set. Each column gives two medians in microseconds after warmup. The order was baseline, candidate, candidate, baseline.

| Unrelated members | Baseline (µs) | Hybrid (µs) |
| ---: | ---: | ---: |
| 0 | 33.49, 33.62 | 32.89, 34.19 |
| 64 | 86.22, 91.96 | 39.94, 41.82 |
| 4,096 | 4,205.53, 4,218.83 | 43.97, 46.04 |

These timings measure repeated polling, excluding insertion and removal costs. To reproduce, set `IGATA_BASE` and `IGATA_BIN` to the baseline and candidate compiler executables and run `bash scripts/perf-component-gc.sh wait`.

## Resolution and background work

Both successful task.return and acknowledged task.cancel end the borrow scope. For a direct GC representation the task releases its loan at resolution. The parked stack still traces the raw reference during later collection. [The GC resource test](../tests/fixtures/gc-object.in) consumes the owner while cleanup is suspended and then forces collection before reading the raw representation on the resumed stack. It covers ordinary return, a callback cancellation and explicit legacy stackful cancellation. Call `component_drive()` to advance outstanding cleanup after receiving Ready or Cancelled. A later trap is reported there.

## Preserving structural types

The [task.return rules](https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/design/mvp/CanonicalABI.md) check result type equality at runtime. A tuple, a record and a fixed list can have the same flattened representation. Two records can have matching offsets but different field labels. The linker interns structural nodes after the schema depth and expansion checks. Names remain in the compiler. Generated code compares integer identities alongside the canonical memory and encoding. Resource IDs follow instance bindings. Defined type aliases use an instance-local cache and structurally equal nodes share an identity throughout the graph.

The same identities distinguish stream and future payloads. The [task result guest](../tests/guests/task-result.wat) checks separately declared equal records, renamed fields, tuple substitution, reordered flags and a mismatched record hidden inside an absent option. It exercises a mismatched guest drop followed by a valid retry. Host-created endpoints are passed to the wrong export first, then consumed by a matching export.

### Live channel lookup

A [paired release run](https://github.com/mkusaka/igata/actions/runs/52757426463) compared structural scans (f2c4007d) with indexed search (b1f8e8ae). The compiler generated 512 streams with distinct flag labels and one stream of u32. Each sample created and closed 1,024 live pairs of the last type. Across two runs per build, the scan medians were 2,034 and 2,040 µs. Indexed lookup took 67 and 69 µs. This benchmark isolates the worst lookup position and includes pair allocation and teardown. To repeat the comparison, set `IGATA_BASE` and `IGATA_BIN` to the corresponding compiler executables and run `bash scripts/perf-component-gc.sh channels`.

A second comparison tested dense one-based IDs (0c28a7fb) against binary search (b1f8e8ae). The [first pair](https://github.com/mkusaka/igata/actions/runs/52758593951) gave 48 and 51 µs for binary search versus 50 and 52 µs for direct indexing. [Six rounds](https://github.com/mkusaka/igata/actions/runs/52759545012) of baseline, candidate, candidate, baseline gave medians across runs of 49.83 and 49.88 µs respectively. The direct variant keeps the number of lookup steps independent of channel count. There was no measurable further throughput improvement for this workload.

## Synchronous adapters and unresolved calls

Core starts and resource destructors run with fresh implicit thread identities, storage and cooperative thread groups. The caller's task is parked during same-instance destruction and remains visible to the collector. The [adapter test](../tests/fixtures/adapter-context.in) checks that a yield preserves each new thread's identity and the outer identity is restored on return. The restricted allocator and post-return rules still apply.

The [exit rule](https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/design/mvp/CanonicalABI.md) permits the last thread to exit without resolving its task. Cooperative callers continue to receive Pending, including after cancellation is requested. The [task result test](../tests/fixtures/task-result.in) interleaves a stackful exit and a callback EXIT with unrelated successful calls. Neither token is recycled. A permanently unresolved task still owns its loans until the instance is discarded. Use the cooperative API to represent this case. A synchronous call has no way to return a pending token.

## Async types with synchronous ABI options

[Canonical lowering](https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/design/mvp/CanonicalABI.md) permits an async function type to use the synchronous ABI. Generated descriptors track the declared effect separately from the canonical option. The type controls entry backpressure and the choice of host protocol. The option controls argument flattening, result storage and whether the caller receives a subtask handle.

A synchronous lower suspends the caller until the callee resolves and never passes the caller's cancellation request to that callee. The scheduler preserves direct return slots, including tail calls and indirect linear result destinations. It retains arguments while admission is delayed. Pending admissions count against the target instance even when the originating call belongs to a sibling. Fresh async-typed calls queue while older entries await admission. Polling an existing entry requires the explicit pressure counter to reach zero.

The [mixed guest](../tests/guests/mixed-async.wat) exercises linear and inferred GC signatures over the same async host function, an indirect tuple return and a nested component with two async-typed synchronous lifts. The [driver](../tests/fixtures/mixed-async.in) checks token changes, repeated polling, queued cancellation before entry, non-cancellable blocked lowers and residual pressure after release.

## Reentry and exclusive execution

[Component invariant 2](https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/design/mvp/Text.md#component-invariants) permits synchronous function types to reenter an instance. The [nested fixture](../tests/guests/nested.wat) previously expected every local lift followed by a lower to trap. It now verifies successful ordinary reentry and a trapped attempt to leave the instance during post-return. The caller keeps its task, loans and local storage across reentry.

Async-typed synchronous and callback lifts require exclusive execution. Callback YIELD and WAIT release the lock. A callback cannot resume while another exclusive implicit thread is parked inside a synchronous call. Stackful async lifts and synchronous function types remain eligible. The mixed-ABI driver exercises this ordering alongside cancellation and queued admission.

## Store lockdown

[Component invariant 1](https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/design/mvp/Text.md#component-invariants)
and the [canonical ABI store](https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/design/mvp/CanonicalABI.md)
require lockdown after a trap. Generated components now enforce this by default.
The first failing execution returns its original trap. Later calls, polls, channel
operations and attempts to restore the same instance return `Trap::ComponentLocked`.
The lock covers all siblings, including calls parked before the failure. The host can
inspect `vm.is_component_locked_down()` or explicitly call `vm.lock_component()`.
Missing exports, rejected arguments before guest entry, stale poll tokens and
acknowledged task cancellation do not by themselves lock the store.

To migrate, discard the failed instance. Create a fresh one or construct an
independent branch with `Instance::from_snapshot(&clean)` from a pre-trap snapshot.
A fork of the failed state remains locked. A trap does not undo guest writes or
external host effects. Trusted diagnostics that intentionally inspect cleanup and
retry on a damaged instance can call `vm.set_legacy_trap_recovery(true)?` before
execution. This opt-in cannot unlock a failed instance. Call
`vm.set_legacy_trap_recovery(false)?` to restore strict enforcement for future calls.
The [lockdown driver](../tests/fixtures/lockdown.in) exercises both policies,
including a host re-export, parallel invocation and a parked sibling.

## Polling parked siblings

The active scheduler maintains a token-to-call index across the entire instance.
A poll resolves its owner before switching to the component. The index moves with
the active scheduler so switching does not clone queued arguments.

The [roots workload](../scripts/workloads/component_roots.rs) alternates 1,024
blocked polls on the last two siblings under backpressure. Each cell reports
two medians in microseconds for that batch, with five warmups and 31 timed samples per run.
The [Instabox comparison](https://github.com/mkusaka/igata/actions/runs/52767142475)
used release guests in baseline, indexed, indexed, baseline order.

| Siblings | Scan | Indexed |
| ---: | ---: | ---: |
| 2 | 69.97 / 70.59 | 38.67 / 39.07 |
| 64 | 149.40 / 146.92 | 56.20 / 54.52 |
| 512 | 832.69 / 805.87 | 71.74 / 72.15 |

Run `IGATA_BASE=baseline-igata IGATA_BIN=candidate-igata bash scripts/perf-component-gc.sh roots`
with both compiler binaries on the search path. The measurement excludes setup,
compilation, cancellation and guest execution.

## Endpoint routing

After the first switch between components, a store-wide directory maps each
endpoint ID to its current owner. Before that switch a local store needs only
its ordinary endpoint table. Reclaim, rollback, forwarding and close update the
directory together with the handle tables. Guest lookups stay local. A host
operation validates the endpoint's host flag and the owner's admission state
before switching. A peer can be resolved across namespaces only after its ID
was obtained from a checked endpoint. The [pipeline test](../tests/fixtures/pipeline.in)
checks re-keying, stale IDs, fork isolation, cross-owner close and final cleanup.

The [initial index](https://github.com/mkusaka/igata/actions/runs/52770080687)
reduced the median time at 512 siblings from 2.00 ms to 117 µs but increased
the two-sibling time from 39–40 µs to 43 µs. Returning the checked endpoint from
the selection function removed repeated lookups. The [second paired run](https://github.com/mkusaka/igata/actions/runs/52770895437)
compared that change plus the index with the original scan. Compare within
the same run because runner speeds vary. These are microseconds per batch of
1,024 pending host reads alternating between the last two siblings. Each
column reports two medians of 31 samples after five warmup batches.

| Siblings | Scan | Indexed with one admission check |
| ---: | ---: | ---: |
| 2 | 31.57 / 30.51 | 26.24 / 26.26 |
| 64 | 144.01 / 145.44 | 49.57 / 49.51 |
| 512 | 1360.88 / 1348.39 | 61.79 / 61.45 |

Use `IGATA_BASE=baseline-igata IGATA_BIN=candidate-igata bash scripts/perf-component-gc.sh endpoints`.
The [workload](../scripts/workloads/component_endpoints.rs) opens and closes all
pairs outside the timed loop.

## Deterministic profile

The [canonical ABI deterministic rules](https://github.com/WebAssembly/component-model/blob/5a1a972d35f3583bc818577cf787ecf21f8bc0a2/design/mvp/CanonicalABI.md)
apply to guest-created error contexts. With `--wasm-profile deterministic`,
`error-context.new` records an empty message without lifting the string.
Malformed UTF-8 and invalid linear ranges are ignored even if the host prefers
to retain messages. The error handle still participates in the normal lifetime
and resource limits. The full profile keeps the previous diagnostic behavior.
Call `vm.set_discard_error_messages(true)` to avoid lifting messages there too.
This preference follows the active instance across component switches. It does
not redact host-supplied values or change existing contexts.

Under the deterministic profile `thread.available-parallelism` reports one
and both spawn forms return zero before resolving a closure or reading a table.
Explicit cooperative thread creation and resumption are separate operations.
The [linear driver](../tests/fixtures/error-deterministic.in) compares the
profile against [full execution](../tests/fixtures/error-full.in), including an
invalid spawn index. The [GC driver](../tests/fixtures/gc-error-deterministic.in)
checks malformed byte arrays and handle cleanup.

## Independent waitable sets

A single delivery cursor shared by the entire instance let frequent events in
one set repeatedly move the next poll of another set back to its first member.
Each set now has its own cursor and an ordered index of unresolved subtasks and
endpoints with pending events. Membership counts include idle endpoints so a
nonempty set still cannot be dropped. Moving a waitable, delivering an event,
closing an endpoint and forwarding a stream all update the receiving set.
Diagnostic enumeration still includes idle members.

A poll visits the suffix after the cursor and then wraps to the prefix.
It copies at most 16 candidate IDs to the stack at a time so polling can reenter
a sibling without keeping a table borrow. The [interleaved test](../tests/guests/fair-poll.wat)
rearms each reader immediately and consumes another set between polls.
The [host driver](../tests/fixtures/fair-poll.in) also tests a group of up to
512 pending subtasks where only the final member can complete on the first pass.

The [paired release run](https://github.com/mkusaka/igata/actions/runs/52777791162)
times 1,024 empty polls of one idle reader plus the listed extra members.
Each cell gives two medians in microseconds after five warmups and 31 measured
samples in baseline, candidate, candidate, baseline order. Input construction
and registration are outside the timed loop. The measurement describes idle
endpoints. Unresolved host subtasks still require actual polling.

| Extra members | Location | Membership scan | Ready index |
| ---: | --- | ---: | ---: |
| 0 | None | 32.19 / 31.58 | 28.75 / 29.00 |
| 64 | Other set | 39.11 / 38.93 | 28.81 / 29.41 |
| 4,096 | Other set | 43.77 / 43.17 | 28.76 / 28.88 |
| 64 | Same set | 681.19 / 681.12 | 28.80 / 28.99 |
| 512 | Same set | 5273.94 / 5344.48 | 28.92 / 28.84 |
| 4,096 | Same set | 69458.90 / 73807.65 | 28.72 / 28.74 |

Reproduce with `IGATA_BASE=baseline-igata IGATA_BIN=candidate-igata bash scripts/perf-component-gc.sh wait`.

## Numeric streams across linear memories

Numeric channel transfers between two linear memories used to copy the complete
payload into a temporary vector. They now call the core memory-copy routine.
It checks both spans and handles overlap and aliased shared memory. The existing
cross-memory byte cap and fuel charge are unchanged.

The [round-trip workload](../scripts/workloads/component_memory.wat) transfers a
byte stream 128 times in both directions between 32-bit and 64-bit memories.
It clears the final byte before each return trip, checks both event payloads
and returns the restored value. The [driver](../tests/fixtures/memory-stream.in)
checks every byte, endpoint cleanup and the first out-of-bounds size.

The [paired release run](https://github.com/mkusaka/igata/actions/runs/52778547967)
reports two medians in microseconds for 256 copies after five warmups and 31
samples in baseline, candidate, candidate, baseline order. The two 256 KiB
baseline results differ substantially, so use the range for that size.

| Bytes per transfer | Staged copy | Core copy |
| ---: | ---: | ---: |
| 64 | 59.97 / 58.36 | 57.01 / 57.76 |
| 4,096 | 81.84 / 80.68 | 68.41 / 65.35 |
| 65,536 | 356.67 / 354.10 | 208.16 / 211.31 |
| 262,144 | 2278.69 / 1151.99 | 580.38 / 590.69 |

Reproduce with `IGATA_BASE=baseline-igata IGATA_BIN=candidate-igata bash scripts/perf-component-gc.sh memory`.

## Canonical string storage

The linear adapters lower UTF-8 directly and use a one-byte copy for the ASCII
arm of compact strings. A compact string can be stored in Latin-1 exactly when
all its UTF-8 bytes are below 0xc4. A uniform UTF-8 width determines the
destination size before calling realloc. The adapter can then fill that
allocation directly. Four-byte scalars expand to a UTF-16 surrogate pair.

Two earlier approaches explain the separate mixed-width path. The [first
direct implementation](https://github.com/mkusaka/igata/actions/runs/52779709499)
reduced the UTF-16 ASCII batch from 4.69 ms to 0.20 ms but increased the
mixed batch from 3.76–3.79 ms to 8.22 ms. A [word-at-a-time size
pass](https://github.com/mkusaka/igata/actions/runs/52780750505) improved
the fixed-width cases but mixed input still took 4.40–4.45 ms versus
2.28–2.34 ms in that run. Mixed UTF-16 therefore retains a single streaming
encode pass and a bounded scratch buffer. The [direct string
driver](../tests/fixtures/direct-strings.in) compares all Unicode scalars
against the standard encoder and checks compact tags for both pointer widths.

GC arrays store one internal field per packed element. A heap now rejects
objects that would exceed its limit even after collection before reserving
the field vector. UTF-16 and compact Latin-1 arrays reserve the exact number
of code units, avoiding a later shrink. The [compact
driver](../tests/fixtures/gc-compact.in) checks four fields plus a header
against a five-slot heap, including non-BMP text. The [GC
comparison](https://github.com/mkusaka/igata/actions/runs/52781119706)
recorded 81.1–83.7 µs versus 78.4–78.6 µs for wide text, while UTF-8 went
from 48.0–49.9 µs to 51.5–51.7 µs. The main benefit of preflight is limiting
temporary storage for rejected inputs.

The [final paired lowering run](https://github.com/mkusaka/igata/actions/runs/52781554755)
used 64 calls per sample with approximately 64 KiB of UTF-8 input per call.
Each value is a median in microseconds over 31 samples after five warmups.
The runs used baseline, candidate, candidate, baseline order. UTF-8 and
mixed-width input still showed some overhead on this runner.

| Encoding and input | Baseline | Specialized |
| --- | ---: | ---: |
| UTF-8 ASCII | 44.29 / 44.13 | 45.02 / 44.88 |
| Compact Latin-1 | 2730.02 / 2705.30 | 1351.72 / 1345.46 |
| UTF-16 ASCII | 3047.42 / 3031.93 | 142.44 / 136.78 |
| UTF-16 three-byte scalars | 1676.52 / 1658.72 | 862.07 / 866.91 |
| Compact four-byte scalars | 2244.95 / 2268.23 | 1687.31 / 1662.78 |
| Compact mixed widths | 2258.03 / 2403.91 | 2574.85 / 2420.99 |

Reproduce with `IGATA_BASE=baseline-igata IGATA_BIN=candidate-igata bash scripts/perf-component-gc.sh text`.
