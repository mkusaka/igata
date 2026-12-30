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
| Propagate constants, simplify local writes, reduce temporary moves | `src/fold.rs` folds integer constants and follows numeric local assignments inside one basic block. It combines adjacent set/get pairs and removes superseded stores while preserving evaluation of trapping producers. Operator indices and original checkpoint costs stay stable. |
| Specialize division, shifts and comparisons | A known nonzero divisor can use wrapping Rust arithmetic. Signed division by negative one retains the overflow trap. Signed remainder handles the minimum integer explicitly through wrapping remainder. Signed and unsigned orderings, masked shifts, bit counts and integer extensions are emitted with fixed types. |
| Merge dispatch arms, reduce redundant control transfers | A non-fragmented conditional can fall straight into a unique successor. The shared final End stays reachable by returns. Merged bodies retain independent fuel charges. Pure countdown loops use bounded batches at pre-tested or post-tested backedges. See `tests/loops.rs` and `tests/fragments.rs`. |
| Self-tail loops and general tail calls | Direct self-tail calls move overlapping arguments, clear scratch state and restart the same activation, including vector halves, reference-local initialization and optional function counts. General and switching calls use explicit guest frames. Deep recursion cannot consume the native stack. |
| Reduce activation accounting, inline short leaves | Bounded integer leaves use a straight-line helper. An invariant stack check may be shared over a counted loop. Igata still enforces depth on every logical call. Counting only cyclic functions would change its public depth contract. |
| Checked and unchecked memory variants | Private scalar accesses select checked slices at generation time. Selected forward copy, fill and wrapping-sum loops check a whole span once and use slice operations. Failed checks take the scalar path to preserve earlier writes and exact fuel. Igata omits unchecked guest pointers, signal-based traps and x86 segment-register memory access. |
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
  [memory64](performance.md#checked-memory64-batches). Shared memory,
  GC array operands, noncontiguous addressing and binary16
  conversions keep the ordinary per-instruction access rules. The early
  [ring experiment](aot.md) did not support a generic memory-loop shortcut.
- Comparison results here are workload-specific. The isolated comparisons
  against wasm2c and wasm2rs use different kernel sets. Runtime checks,
  optimizer settings and host interfaces differ, so these experiments do
  not establish a general throughput ranking.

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
