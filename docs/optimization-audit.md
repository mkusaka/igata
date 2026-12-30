# Optimization audit

## Scope and sources

This is a comparison of techniques and tradeoffs, not a claim of identical
generated code or performance. Igata runs its own lowering over validated Wasm.
None of the following projects is a dependency of the compiler or generated
guests. The optional [WABT timing harness](aot.md) and
[wasm2rs comparison](performance.md#isolated-translator-comparison)
invoke external tools in temporary directories.

- [wasm2rs 0.8.1](https://docs.rs/crate/wasm2rs/0.8.1), source revision
  [c369eb4b](https://github.com/hirosassa/wasm2rs/tree/c369eb4b92faf1e4f6e6750b3977a0e3069b463b).
  The audit inspected the published crate, including the code generator,
  runtime generators, CLI options and benchmark notes. The crate archive
  SHA-256 was `8e281401e6d3d8004cb18cce994fbc3ff52cca62d6f03c038e7a262dc3af1971`.
- [wasm2rs c19d65c2](https://github.com/hirosassa/wasm2rs/tree/c19d65c2eab112de0931edc9f0fe9aa214d9c433).
  The [12-commit comparison](https://github.com/hirosassa/wasm2rs/compare/c369eb4b92faf1e4f6e6750b3977a0e3069b463b...c19d65c2eab112de0931edc9f0fe9aa214d9c433)
  changes the shared memory RMW implementation. The function generator
  change updates a comment. Other files cover tests, CI and measurements.
- [WABT 1.0.36 C emitter](https://github.com/WebAssembly/wabt/blob/1.0.36/src/c-writer.cc)
  and [wasm2c runtime options](https://github.com/WebAssembly/wabt/blob/1.0.36/wasm2c/README.md).
- [Binaryen version 123](https://github.com/WebAssembly/binaryen/tree/version_123/src/passes),
  especially `SimplifyLocals`, `CoalesceLocals` and `OptimizeInstructions`.
  These are Wasm-to-Wasm transformations. Igata can apply local equivalents
  in its internal representation without changing the original guest bytes
  or requiring an external preprocessor.

## Decisions

| Reference technique | Igata implementation and checks |
|---|---|
| Restrict generation to reachable exports, prune unused functions | `plan_functions` retains exports and start, follows direct uses, conservatively accounts for indirect targets and validates skipped bodies. Identical live bodies of compatible type share code. Binary16 sites keep separate identity. See `tests/compiler.rs` and `tests/optimizer.rs`. |
| Inline stable expressions, materialize values that may change, bound expression nesting | `src/lower/expressions.rs` buffers up to 16 scalar operations. Every local mutation first saves older pending reads. Calls, memory access, potentially trapping operations, control edges and fragment cuts flush the buffer. Discarded total expressions need no assignment. |
| Propagate constants, simplify local writes, reduce temporary moves | `src/fold.rs` folds integer constants and follows numeric local assignments inside one basic block. It combines adjacent set/get pairs and removes superseded stores while preserving evaluation of trapping producers. Copy chains collapse to the oldest live source. Each source write advances its version and invalidates earlier aliases. Block starts and dead instructions clear the copy map. Operator indices and original checkpoint costs stay stable. |
| Specialize division, shifts and comparisons | A known nonzero divisor can use wrapping Rust arithmetic. Signed division by negative one retains the overflow trap. Signed remainder handles the minimum integer explicitly through wrapping remainder. Signed and unsigned orderings, masked shifts, bit counts and integer extensions are emitted with fixed types. |
| Merge dispatch arms, reduce redundant control transfers | A non-fragmented conditional can fall straight into a unique successor. The shared final End stays reachable by returns. Merged bodies retain independent fuel charges. Pure countdown loops use bounded batches at pre-tested or post-tested backedges. See `tests/loops.rs` and `tests/fragments.rs`. |
| Self-tail loops and general tail calls | Direct self-tail calls move overlapping arguments, clear scratch state and restart the same activation, including vector halves, reference-local initialization and optional function counts. General and switching calls use explicit guest frames. Deep recursion cannot consume the native stack. |
| Reduce activation accounting, inline short leaves | Bounded integer leaves use a straight-line helper. An invariant stack check may be shared over a counted loop. Igata still enforces depth on every logical call. Counting only cyclic functions would change its public depth contract. |
| Checked and unchecked memory variants | Private scalar accesses select checked slices at generation time. Selected forward copy, fill and wrapping-sum loops check a whole span once and use slice operations. Failed checks take the scalar path to preserve earlier writes and exact fuel. Igata omits unchecked guest pointers, signal-based traps and x86 segment-register memory access. |
| Shared atomic fetch operations | [Bounded countdowns](../src/lower/atomic_batch.rs) use typed atomic words for invariant byte, halfword, word and doubleword accesses. Each guest update remains a separate sequentially consistent operation. Scalar and changing-address operations keep the byte-buffer lock. |
| SIMD register operations | Generated code specializes integer, bitwise, floating-point and relaxed SIMD opcodes. The register fixture exercises 233 instructions, including immediate lane shapes. The optional hardware path operates on registers only. Portable packed arithmetic has independent lane tests. See [measurements](performance.md#integer-comparisons-and-products). |
| Keep large Rust functions tractable, outline and partition dispatch | Fixed slot banks avoid a Rust binding per Wasm local. Larger bodies split at block boundaries or bounded instruction intervals. Oversized fragment groups can be compiled in separate crates. See `tests/sharding.rs`. |
| Reduce rustc input and parallelize code generation | Data is packed into a binary side file. Small scalar expressions eliminate intermediate assignments. SIMD support is conditional. [Function workers](performance.md#parallel-generation) balance encoded bytes and restore source order for results and diagnostics. Unchanged files retain their timestamps and large packages are balanced by generated bytes. |
| Instrument hot functions, separate cold code and tune native optimization | Function counts are opt-in. In balanced multi-package builds a supplied hot profile allows separate cold packages with stable Cargo size optimization. Other profiles preserve their level. LLVM PGO and LTO are available independently. The [Lua comparison](performance.md#cold-packages) reports the observed runtime tradeoff. |
| Trap behavior, deadlines and cancellation | Explicit typed results, cooperative checkpoints and cancellable atomic waits preserve host control. The exact fuel budget prevents deleting an empty but charged branch chain without an equivalent checkpoint. |

## Limits of the comparison

- The optimizer reasons locally about integer expressions and validated loops.
  It has no whole-program SSA allocator or general alias analysis. In particular
  it cannot silently change the observable stack quota by renumbering all
  declared locals. Fixed slot banks retain stable positions for exception
  handlers, live frame roots and continuations.
- General Wasm pre-optimization can change instruction counts, function IDs,
  debug offsets and entry names. The compiler does not invoke Binaryen before
  validating the input. Profiles must match the exact module being compiled.
- Checked batching handles multiple private memories with memory32 and
  [memory64](performance.md#checked-memory64-batches). Ordinary shared loads and stores,
  GC array operands, noncontiguous addressing and binary16
  conversions keep the ordinary per-instruction access rules. The early
  [ring experiment](aot.md) did not support a generic memory-loop shortcut.
- Comparison results here are workload-specific. The isolated comparisons
  against wasm2c and wasm2rs use different kernel sets. Runtime checks,
  optimizer settings and host interfaces differ, so these experiments do
  not establish a general throughput ranking.

### Branch table ranges

The emitter combines adjacent `br_table` entries at the same target depth
into a Rust range arm. Entries at the default depth use the wildcard arm.
A table containing only the default depth jumps directly after evaluating
the selector. Target argument moves and fuel accounting retain their
ordinary behavior.

The decoder still visits every entry. Nonadjacent runs at the same depth
retain separate arms, so alternating targets can still generate large
matches. The [regression](../tests/large_branch_tables.rs) checks dispatch
and selector traps and caps the generated body file for a 2,054-entry
fixture below 16 KiB. That cap is a regression threshold. Compile time
and peak memory are separate measurements.

### Integer load reductions

The count-controlled path also accepts ADD, SUB, MUL, AND, OR and XOR
with any of the twelve integer loads. The generator extends signed loads
before applying the operation in the accumulator's own width. A checked
span covers unaligned little-endian elements. The existing per-block
fuel calculation and scalar fallback still apply. A memory64 differential
guest compares the two paths on 20,160 combinations of load, operation,
address, count and fuel, including partial spans and overflowing offsets.

### Descending contiguous ranges

The memory loop matcher recognizes both subtraction and addition of a
negative stride. A descending batch stops before a raw address wraps,
even if a static offset would keep the effective address positive.
An overlapping copy whose destination starts below the source must
read its own earlier writes. The implementation limits a single move
to the intervening distance and falls back for sub-element distances.
Reductions visit chunks in reverse order. The differential guest covers
2,268 combinations across two address widths, offsets, overlaps, partial
fuel, zero counters and end-of-memory traps. It compares return values,
remaining fuel and every byte of both memories against scalar loops.

[Paired run](https://github.com/mkusaka/igata/actions/runs/52747809502)
on Instabox, median of three process medians in ns per element. Each
process checked memory and the result on every 8,000-element invocation
and measured 101 invocations after three warm-ups.

| Descending operation | Batch | Scalar control |
| --- | ---: | ---: |
| Copy four bytes | 1.1362 | 2.9525 |
| Fill one byte | 0.0175 | 1.3438 |
| Sum four bytes | 0.0638 | 1.6113 |

The scalar controls take the unit decrement as a parameter to prevent
batching. The intervals exclude data preparation and result checks.

## Upstream follow-up through c19d65c2

The upstream experiments cover several independent decisions.
The same revision also expands regression coverage. Igata's
[typed cleanup fixture](../tests/guests/legacy_cleanup.wat) includes
both unreachable and active handlers, nested rethrows to either depth
and a delegate that skips an intermediate handler. Its
[driver](../tests/legacy_cleanup.rs) uses abort builds with warnings
denied, verifies cleanup side effects and retries after fuel exhaustion.
The [thread suite](threads.md) compares all atomic widths with V8.

- [Depth tracking](https://github.com/hirosassa/wasm2rs/blob/c19d65c2eab112de0931edc9f0fe9aa214d9c433/docs/call-depth-self-field.md)
  and [nested control flow](https://github.com/hirosassa/wasm2rs/blob/c19d65c2eab112de0931edc9f0fe9aa214d9c433/docs/flatten-vs-nested.md)
  measure changes to generated native calls. Igata's explicit guest
  frames already keep the activation count in the instance. Unwinding
  restores the count. Bounded dispatch fragments limit large Rust bodies.
- [Effective addresses](https://github.com/hirosassa/wasm2rs/blob/c19d65c2eab112de0931edc9f0fe9aa214d9c433/docs/llvm-preempt-inline-ea.md),
  [memory slice hoisting](https://github.com/hirosassa/wasm2rs/blob/c19d65c2eab112de0931edc9f0fe9aa214d9c433/docs/llvm-preempt-hoist-mem-slice.md)
  and [loop range hints](https://github.com/hirosassa/wasm2rs/blob/c19d65c2eab112de0931edc9f0fe9aa214d9c433/docs/llvm-preempt-loop-range.md)
  did not establish a repeatable gain for the studied shapes. Igata
  inlines scalar address helpers and takes one checked span for recognized
  contiguous loops. It makes no unchecked assumptions about loop bounds.
- [Repeated bounds checks](https://github.com/hirosassa/wasm2rs/blob/c19d65c2eab112de0931edc9f0fe9aa214d9c433/docs/redundant-bounds-checks.md)
  estimates the gain from removing checks dominated by earlier spans.
  Igata uses a safe private slice when a dominating access proves the
  entire range. Shared, growing and aliased memories use separate paths.
- [Atomic inlining](https://github.com/hirosassa/wasm2rs/blob/c19d65c2eab112de0931edc9f0fe9aa214d9c433/docs/rmw-atomics-inline.md)
  distinguished call overhead from contention. The
  [contention study](https://github.com/hirosassa/wasm2rs/blob/c19d65c2eab112de0931edc9f0fe9aa214d9c433/docs/rmw-contended-fetch.md)
  compared retry loops with direct operations on AArch64. Igata's scalar
  baseline uses an exclusive memory lock, so those results cannot predict
  the speedup below.

### Invariant atomic countdowns

The [first prototype](https://github.com/mkusaka/igata/actions/runs/52762942799)
took a read guard per scalar operation. It introduced extra synchronization
and was discarded. The final implementation acquires one guard for at most
64 fully funded iterations. Each iteration executes the original add,
subtract, and, or, xor, exchange or compare-exchange at its declared width.
The final old value may be stored in an independent local. Any dependency
on the counter or destination uses scalar lowering. The first access can
trap before extra fuel is charged. Polling resumes at the next batch.

The published word lives separately from the byte buffer. Same-width
accesses at the same address may proceed concurrently. A byte view,
overlapping width change, wait, notification or growth operation drains
the active readers and writes the word back under the memory lock.
This avoids constructing overlapping atomic references. Targets without
64-bit atomics repeat the scalar operation. The
[compiled guest test](../tests/atomic_loops.rs) compares all 49 RMW
instructions against ordinary loops in single and split crates, including
misalignment, out-of-bounds addresses and partially funded final batches.
[Runtime tests](../tests/atomic_fetch.rs) also mix host writes and guest
accesses of different widths.

The [Instabox release run](https://github.com/mkusaka/igata/actions/runs/52764630955)
compared two generated exports on the same host. Both incremented one
shared i32 a total of 1,048,576 times across all agents. The scalar
control reads its decrement from a parameter. The
[driver](../tests/fixtures/atomic_bench.in) checks the final value and
alternates run order. Times are medians of seven wall-clock samples
in milliseconds, excluding agent setup.

| Agents | Scalar | Bounded fetch |
| ---: | ---: | ---: |
| 1 | 22.543 | 5.267 |
| 2 | 58.775 | 10.025 |
| 4 | 80.276 | 14.123 |
| 8 | 96.877 | 14.191 |

This measures contended addition with a fixed address. It includes
checkpoint and dispatch savings and does not isolate the hardware
instruction. Run
`cargo test --locked --test atomic_loops generated_shared_rmw_cost -- --ignored --nocapture`
to compare that layout with agents using separate addresses 64 bytes apart
in the same shared memory. The latter removes contention on the guest
word while retaining the runtime's shared memory synchronization. Both
layouts use the same total operation count and check each target word
outside the measured interval.

### Reusing a proven private memory range

The [span pass](../src/lower/spans.rs) recognizes a stable local address
followed by scalar loads and stores in a single block. The first access
must already reach the furthest byte. The pass can extend the checked
slice towards lower offsets because offsets are unsigned and the base
cannot change. A later store to a higher address keeps its own check.
This preserves earlier side effects before a trap. All accesses remain
in source order. Each group uses a single safe slice of at most 4 KiB.
A local write to the base, call, growth operation, control edge or
unrecognized instruction ends the group. Fragmented bodies, array
operands, binary16 substitutions and shared memory keep scalar checks.

The [release comparison](https://github.com/mkusaka/igata/actions/runs/52766241845)
uses two generated exports per shape. Moving a no-op between the local
read and memory instruction prevents recognition in the control while
retaining identical block costs. Times are medians in milliseconds over
11 alternating samples. Each sample makes 5,000 calls over 2,048 records
of 32 bytes each, including the result check.

| Eight accesses per record | Scalar | Checked slice |
| --- | ---: | ---: |
| i32 sum | 23.772 | 22.693 |
| Mixed loads from memory64 | 26.671 | 24.918 |
| Descending i32 stores | 22.862 | 17.272 |

An [earlier sum-only run](https://github.com/mkusaka/igata/actions/runs/52765722337)
was nearly tied. The store case provides the clearest evidence on this
host. The [test](../tests/private_spans.rs) also checks all scalar load
types, partial fuel, address overflow, shared memory and the effect of
a store preceding a failing load. Repeat with
`cargo test --test private_spans -- --include-ignored --nocapture`.
