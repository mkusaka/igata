# Runtime contract

Each fresh core instance allocates Rust-owned linear memories, independently sized tables and separate global slots. Forks and borrowed snapshot captures copy private memory and preserve shared memory identity. See [threads](threads.md) for the resulting isolation boundaries. Each scalar or reference slot occupies a `u64`. The low 32 bits hold a zero-extended i32 or a binary32 bit pattern. An i64 or binary64 occupies the full slot. A null function reference uses `u64::MAX`.

Modules using SIMD keep a parallel high half for vector registers. Use `invoke128` to pass and return vectors as little-endian packed `u128` values, with lane 0 occupying the low bits. Scalar results are zero-extended. The regular `invoke` entry rejects signatures containing vectors. Memory operations use checked byte slices and accept unaligned addresses. Portable Rust is the default implementation. The compiler emits seven bitwise and truth operations directly and specializes 77 integer operations by opcode. Portable builds use packed integer arithmetic for wrapping addition and subtraction, comparisons, absolute value, negation and selected products.

Enable `--features native-simd` on the generated Cargo project for SSE2 on little-endian x86-64 or NEON on little-endian AArch64. The target must enable the corresponding feature at compile time. Other targets keep the portable implementation. This setting propagates to the support crate in split builds. It selects register intrinsics for wrapping arithmetic, saturating arithmetic, integer comparisons, absolute value, negation, minima and maxima, rounded unsigned averages and 16-, 32- and 64-bit multiplication. Unsafe code is confined to a helper that reinterprets 128-bit integers as integer vectors by value. Memory access and bounds checks stay in safe Rust.

Relaxed SIMD selects particular allowed results, including fused multiply-add, bitwise lane selection and saturating conversions. It does not promise bit-identical results to every other engine for relaxed operations.

The default host `()` rejects imports. A host implementation is trusted code. It receives mutable guest bytes for the duration of each call and must bound its own allocations, I/O, deadlines and permissions. Borrowed snapshots clone the host according to its own clone semantics. Restoring guest state cannot roll back external effects.

## Branching a saved instance

At an export boundary, `instance.into_snapshot()` moves the runtime and
host into a checkpoint. Cloning the checkpoint shares its stored runtime
and clones the host using its own `Clone` implementation. The first mutable
access through `private_memory_mut(index)` copies the runtime if another
checkpoint still shares it. This detaches **all private memories** at once.
Reads through `private_memory(index)` avoid that copy. Both operations
return `None` for shared or imported host-backed storage and invalid
indices. Index zero is the primary runtime buffer, which is empty for a
module without memory. Empty buffers never trigger a copy.

```rust
let saved = instance.into_snapshot();
let mut branch = saved.clone();
branch.private_memory_mut(0).unwrap()[0] = 42;
let modified = branch.into_instance();
let original = saved.into_instance();
```

The example assumes a nonempty private memory at index zero and a cloneable
host. Consuming the last owner with `into_instance()` reuses its buffers.
Consuming one of several owners first copies its private state. The
consuming round trip also works with a host that cannot be cloned.
Shared memories and cancellation tokens keep their identities across
branches. Deadlines remain absolute. To roll back an existing instance
under its current limits, use `restore` instead.

Restoring preserves the target's remaining fuel, absolute deadline and
request cancellation token. Restoring an older snapshot cannot disarm a
current cancellation request. The runtime checks saved linear memories,
tables and GC heap usage against live quotas before replacing guest or
host state. A failed quota check leaves the target unchanged.

A growth request counts all memories, including every index that aliases
the same imported buffer. For example, one private page and two bindings
to a one-page import consume three pages. Growing that import by one page
raises the total to five and fails if the caller's current limit is four.
An imported buffer also retains the limits registered by its owners.

Run `cargo test --release --test snapshot_cost -- --ignored --nocapture`
to compare fork, checkpoint clone and first-write latency for 64 KiB and
4 MiB private memories. Each operation reports 101 samples after warm-up.

## Limits

| Limit | Default | Semantics |
|---|---:|---|
| Linear memory | 1,024 pages (64 MiB) | The cap spans all memories. Each memory also obeys its declared maximum. |
| Table | 1,048,576 entries | The total quota covers every table. Growth fails before mutation when over quota. |
| Call depth | 512 | Explicit guest call frames are separate from the native stack. |
| Stack | 1,048,576 slots | Includes locals and operands. |
| Fuel | 100,000,000 | A cumulative budget decremented at generated checkpoints. |
| Deadline | None | An optional monotonic instant checked at checkpoints. |
| Cancellation | False | An atomic flag, shared when limits are cloned. |

Growth instructions return the all-ones sentinel of the relevant address width if capacity or allocation checks fail. An initial size over quota fails instantiation with `ResourceLimitExceeded`. Memory and table bulk writes validate both ends before mutation. Checked effective addresses prevent displacement wraparound. Out-of-bounds access returns a typed trap.

Budgets are cooperative. A memory copy, a host call or an allocation can outlast a deadline before the next checkpoint. Fuel does not measure wall time. The page and stack caps constrain specific guest resources, not total process RSS. Parsing, compilation, snapshots, result vectors, allocator overhead and host work consume separate resources. Run the build and execution in restricted processes with OS quotas when a hard limit is required.

## Continuation quotas

The current register window, suspended callers and parked continuations
share the stack-value limit. A parked context costs its low register
count, one header and one entry per saved call frame. A vector register
uses the same logical slot count as a scalar. The store caches its total
slot use and the depth of the active continuation chain. A normal call
return in a switching module rechecks its budget because the callee may
have parked another handle. A resume checks the entire saved frame, even
when its destination and all supplied arguments fit in a shorter prefix.

Creating or binding a continuation that would exceed storage returns
`ResourceLimitExceeded`. Running a frame with too few remaining slots
or excessive active call depth returns `StackOverflow`. Stored handles
are one-shot. Dropping the guest reference alone does not reclaim the
parked context. A stored context is released when consumed or when the
instance is destroyed.

`cargo test --test continuations` runs generated guests with panic abort.
The limit cases cover creation at four versus five slots, binding at
three versus four, and a nested resume that needs sixteen slots even
though the first supplied value fits at fifteen. Two other cases verify
that a retired sixteen-slot callee releases its scratch space and that
the same buffer cannot hide a saved handle when a larger caller resumes.

## Verification

- `cargo test --test tables` runs a generated three-table crate with abort-on-panic, split code generation, overlapping lifetimes of snapshots and tables, indirect calls, growth limits and dropped element segments.
- `cargo test --test runtime` covers resource caps, address overflow, sign extension, unaligned access, overlap, dropped segments, division, NaNs, signed zero and conversions.
- `cargo test --test differential` uses Node.js to run a reproducible V8 oracle over 177 exports and 96 inputs per export. These include all integer constant folds and cases with dead code, mixed scalar and vector values, branch joins and code fragments. Integer wrappers pass float bits across the ABI. Comparisons include final memory bytes, global state and an ordered import trace. Floating-point results accept NaN payload differences. Arithmetic and memory traps are compared as trap outcomes.
- The [ARM64 workflow](../.github/workflows/arm64.yml) runs the SIMD and flexible vector tests on native Linux and macOS hosts. It checks the target architecture and NEON support before running the tests. It also builds and runs the component start and re-export fixtures on both systems. The portability job separately runs `cargo check` for the compiler and a generated native-SIMD guest. Its ARM64 targets include Linux, macOS, Windows, iOS and Android. It also checks x86-64 Windows and musl Linux. Mobile checks cover type checking only. Linking and device execution require separate tests.
- The [freestanding compilation fixture](../tests/fixtures/gc-no-std.rs) builds the GC heap and continuation storage against `core` and `alloc` for `thumbv7em-none-eabi`. It supplies the trap variants used by those modules. A complete generated guest still requires `std` for services such as deadlines, synchronization and host I/O.
- `cargo test --test simd` compares two input sets on each of 213 standard non-memory SIMD numeric instructions against independently constructed V8 modules. Relaxed instructions have separate smoke tests. A three-crate split runs 64 inputs for each of the 84 specialized operations against `simd::eval`. Repeat with `cargo test --features native-simd --lib --test simd` to exercise the hardware implementation on supported targets and compare all 77 hardware operations with portable arithmetic on 1,024 input pairs each.
- `bash scripts/spec.sh` fetches the pinned upstream WAST scripts listed in `tests/fixtures/spec-files.txt`. Set `IGATA_SPEC_DIR` to use pre-fetched files. Set `IGATA_SPEC_PREFIX=simd` to run only SIMD scripts. The harness compares exact return bits, canonical and arithmetic NaN patterns, and expected trap kinds. Negative cases check text encoding, compilation, linking or initialization at the stage requested by the directive. The harness does not compare validation diagnostics. Unsupported directives fail the selected scripts.
- The previous [full run](https://github.com/mkusaka/igata/actions/runs/52777552571) checked 317 scripts, 59,960 invocations and 6,218 negative cases. Thirteen additional pinned proposal scripts individually passed local checks with generated Rust execution for invocation cases: stack switching (36 invocations, 15 negative cases), acquire-release threaded execution (17 invocations), shared reference equivalence (82 invocations, 10 negative cases), shared i31 (65 invocations), and nine declaration/validation suites (arrays, legacy canonical builtins, functions, GC unreachable, globals, polymorphism, structs, tables, types; 154 negative cases). All had zero unsupported directives. The expanded manifest requires 330 scripts, at least 60,160 invocations and 6,397 negative cases. The expanded full run is still pending. Set `IGATA_CHECK_SPEC_TOTALS=1` to apply the check to a pre-fetched copy; prefix selections skip the full-suite comparison. Review the manifest and counts together when updating the upstream revision.
- The pinned historical `shared-draft` profile validates shared initializer references and legacy canonical thread declarations without widening current component validation. Declaration-only builtin fixtures verify both positive definitions and expected rejection, not execution of thread workloads.
- `cargo test --release --test throughput -- --ignored --nocapture` times an integer dependency chain in generated code against native Rust. Set `IGATA_BENCH_PROFILE` to change the guest profile. The harness verifies a checksum and reports median nanoseconds per iteration across 11 runs, guest build time and binary size. This microbenchmark excludes most workloads, including floating point, memory bandwidth and host imports.

## Upstream coverage boundary

The pinned selection covers scalar math, comparisons, conversions, branches, loops, locals, calls, stack exhaustion, memory redundancy, modern exception handling and selected SIMD operations. The br_table script initially failed because it requires multiple tables and indexed function references. Both are now covered, including tests for table growth, null values and element bounds. The f32 script exposed platform-dependent rounding of signaling NaNs. The runtime now sets the quiet bit for such arithmetic inputs and preserves the payload for bitwise operators.


The exception fixtures cover `throw`, `throw_ref` and `try_table`, including nested catches, rethrows, tag aliases, imported exceptions and ordinary traps that bypass catch handlers. A fixture host models the stateless `test.throw` function. The harness verifies that its source guest throws the exported `e0` tag, then resolves the receiving module's imported tag index. Without an import of that tag, the callback uses the foreign tag sentinel. The host interface supports payload-free exceptions in this direction. This does not implement general-purpose module registration, payload transfer across instances or `assert_unlinkable` from `tag.wast`.

## Aggregate values and collection

The object heap stores arrays and structs in nonmoving slots. Handles include a generation and a slot index. Null, stale, out-of-bounds and wrong-kind accesses return typed traps. An i31 reference is an immediate value and does not allocate. Packed field reads truncate to 8 or 16 bits before signed or unsigned extension. Dynamic element segments run their initializers once per instance. Plain function-index segments borrow static data.

Concrete cast and type-test sites share a single canonical parent table. The earlier generator walked every type and emitted descendant lists at each site. The parent table keeps each site independent of descendant count, and exact matches avoid the table. Other checks walk the validated parent chain. A regression test compares the generated expression for one and 4,096 subtype declarations.

Host-provided external reference IDs occupy the low 32 bits. Reserve the upper bits for guest handles and the all-ones null sentinel. The two extern/any conversions preserve the raw representation, including tagged guest values returned through externref. The upstream i31 fixture registers an immutable exported global and reads it through the receiving host. That registration works for immediates only.

The heap quota counts one header per object and one value per field or array element, including packed fields. It starts at the configured stack-value limit. A zero-length object still costs one slot. Allocation over quota returns `ResourceLimitExceeded`. The quota is a logical count. Metadata, backing capacity, mark worklists and snapshots use additional memory.

Call `instance.rt.collect(&host_roots)` at an export boundary. Include every guest reference retained by the embedding application, including values held by the host implementation. Collection scans globals, all tables, passive element segments and stored exception payloads. A nonrecursive mark pass follows heap references, then frees unmarked objects, including cycles. A scalar whose bits match a live handle may conservatively retain an object. The host must not reuse raw references across independent instances or snapshot branches. These handles are instance-local values, not unforgeable capabilities.

`cargo test --test gc` exercises nested constant expressions, packed fields, arrays, i31 operations, quota failures, stale references, cycles and a 50,000-object chain. The selected upstream scripts also cover reference equality, i31 arithmetic, casts, type tests, array copies, fills and construction from data and element segments. Explicit collection is the default. This is partial Wasm GC support. No claim is made for the entire proposal, general cross-module linking or a precise moving collector.

## Collection during execution

Call `vm.rt.heap.set_automatic(true)` to collect when an aggregate allocation
would exceed the object quota. The driver preserves suspended frames and
the current allocation site scans its operands and locals. The collector
also sees globals, tables, elements, exceptions and object edges. Numeric
values that look like object references can conservatively retain objects.

Use `vm.rt.heap.pin(handle)?` before retaining a guest object in the host
across allocating invocations and `vm.rt.heap.unpin(handle)?` when done.
Pins are counted. An unbalanced unpin or a stale handle returns a trap.
Hosts which retain references inside imports must keep automatic collection
disabled unless they arrange to root these references. Explicit collection
at export boundaries is still available. Snapshots copy pin state.

The generated GC regression runs 10,000 iterations on a 40-slot heap with
live objects in two activations and pinned host storage. It checks that
releasing the last pin makes the handle collectible. Function subtyping is
also included in reachability analysis, runtime indirect calls and casts.

## Stack switching and exception delivery

The compiler decodes the current switch opcode using wasmparser 0.264,
matching the text encoder. It lowers `cont.new`, `cont.bind`, `resume`,
`resume_throw`, `resume_throw_ref`, `suspend` and `switch` into transitions
in the generated dispatch loop. A continuation owns its saved registers,
return PCs and handlers. The store consumes the old handle on bind or
resume. A second attempt traps. A suspended call can return to an outer
handler across multiple guest frames. An exception injected into a fresh
continuation propagates to the parent before the body runs.

The [regression](../tests/guests/continuations.wat) covers vector arguments,
one-shot reuse, unhandled suspension, forwarding an exception reference,
switching between peers and recovery after traps. The runtime retains
unconsumed handles until use or instance disposal. Suspended contexts are
bounded by the stack budget and contribute to conservative GC roots.
Use `IGATA_SPEC_PREFIX=stack- bash scripts/spec.sh` for the pinned proposal
fixtures. Inter-instance continuation transfer is outside this interface.

Legacy C++ exception tables use lexical try regions with ordered tag
selection, catch-all, rethrow and delegation. Traps bypass the handlers.
See [the model test](llama.md) for a full C++ guest.
