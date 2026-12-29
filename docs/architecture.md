# Compiler decisions

## Trust boundary

The compiler accepts core Wasm modules and WAT files. The optional `components` feature adds [binary component input](components.md). The validator checks each function, including code eliminated from the output. Unsupported features are rejected. The trusted computing base includes the translator, generated support code, toolchain and host callbacks. Source generation does not establish equivalence to a particular C build. Preserve the recipe lock, tool versions and the upstream project's own tests.

## Lowering

1. Decode the module, canonicalize equal signatures and enumerate initializers, imports and exports. Preserve original indices even when code is removed.
2. Walk calls from selected exports and the start function. A reachable indirect call keeps all compatible targets. Reuse the function implementation for byte-identical bodies with equal types. Preserve the original table identity.
3. Validate each body while recording stack height, reachability, byte offsets and control labels. Resolve loop branches to the start with block parameters and other branches to the continuation with block results. Emit Rust basic blocks over fixed value slots. No Wasm instruction stream is decoded at execution time.
4. Keep caller locals and live operands below the callee's argument window. Ordinary calls save an explicit continuation and tail calls reuse the frame. Returning places multiple results in the caller's argument slots. The generated loop dispatches between blocks inside one function. Host imports are the only direct path to host services.
5. Charge fuel before each basic block. This keeps loop checks without one counter update per arithmetic instruction. Execution may stop before a block whose total charge exceeds the remaining budget. The deadline and cancellation checks are cooperative.
6. Write changed files in deterministic order after bounded parallel batches. Split builds isolate the checked support crate and distribute code files across Cargo packages. Run Cargo with a low job count when memory is constrained. File splitting alone leaves rustc processing one crate.

## Performance choices

Scalar slots hold raw 64-bit patterns. SIMD modules maintain a second high half. The default vector implementation uses Rust lane operations and packed arithmetic. The optional `native-simd` feature in the generated project enables selected SSE2 and NEON integer operations when the target supports them. Only the register conversion and intrinsic helper permits unsafe code. Memory access stays checked in both builds. Explicit wrapping arithmetic preserves Wasm semantics in debug and release. Typed wrappers expose signed Rust integers and native floats.

The balanced and speed profiles can inline nonrecursive integer leaves. Their temporary frames are bounded, and fuel, stack and depth checks stay active. Instrumentation disables substitution so call counts remain observable. A profile guides the inlining budget and cold annotations. Use only counts from the same module revision. LLVM PGO is a separate technique.

A direct pointer backend would enlarge the safety review surface. The current implementation uses checked Rust slices and emits a single slot-count guard to expose bounds to the optimizer. The explicit frame design trades some call overhead for predictable recursion limits. A portable default matters more than a microbenchmark that disables protection.

## Known limits

The compiler does not recover source-level aliasing or ownership from bytecode. The binding generator uses header metadata and explicit policy. Supported C++ interfaces require wrappers for complex types. [Shared memory and threads](threads.md) cover atomic operations, worker spawning and a compiled pthreads guest. The [stack switching tests](../tests/continuations.rs) exercise continuation handlers in generated Rust. A complete optimizing SSA pipeline, source-level debug reconstruction, full GC coverage, full component linking, full WASI Preview 2 and unrestricted POSIX compatibility remain outside the verified feature set. No claim of complete upstream compatibility follows from passing the selected scripts.


## Scale and feature boundaries

The compiler emits a single data payload per module. It batches neighboring
constant-offset segments into static records. Each dynamic offset ends the
batch so overlapping writes and passive segment indices retain their original
order. The allocator smoke test in [workloads](workloads.md) motivated this
change. Large basic-block groups can also be split inside one Wasm function.

GC object operations have an explicit collection API and a bounded heap.
See [runtime](runtime.md) for roots, supported casts and caveats. Legacy
exception handling supports try, catch, catch_all, rethrow and delegate. A
saved exception handle survives nested calls. Modern try_table uses the guest
exception unwinder.

Build with `cargo build --locked --features components` to inspect a component.
Use `igata inspect input.wasm` to list embedded core definitions in binary order
and `igata compile input.wasm --extract-core 0 -o guest` to translate one.
Validation covers the enclosing component, including nested components.
Imported modules do not count toward the index. The extracted guest needs
its own host implementation. Omit `--extract-core` to link supported component
graphs and generate canonical adapters. See [components](components.md) for
WIT inspection, the Preview 2 command runner and the supported subset.
