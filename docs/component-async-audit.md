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
- A cancellable wait gives a pending cancellation priority over ordinary ready events. Direct synchronous channel copies remain blocked until the operation makes progress or the peer closes. An asynchronous copy can be cancelled through the endpoint protocol.
- A pending lower keeps the borrow alive until the terminal subtask is dropped. A terminal host poll trap or unsolicited cancellation has no remaining continuation. Cleanup removes membership, the subtask and its loan counts. The resource fixture tests successful revocation, terminal failure and unsolicited cancellation, then releases the original guest owner.
- The host owns its I/O. A synchronous host method already executing arbitrary blocking code must cooperate for cancellation to take effect.

The live-input, resource, borrow-scope, gc-queued and gc-mixed-stream guests cover resumable calls and ownership boundaries. See [GC representation details](component-gc-details.md) for channel slots and [measurements](component-gc-performance.md) for performance methodology.

## Verification

Run the component, collector and parser tests with `cargo test --locked --features wit --lib --test component --test gc`. Generated guests execute the linked code in fresh packages. Validation-only tests reject mismatched closure sharedness, invalid capture types and extra results.
