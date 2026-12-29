# Engineering record

## 2026-12-30

This is a record of observed milestones against the [plan](roadmap.md).
Re-run the linked tests for the particular revision and guest you ship.
The project is experimental.

| Stage | Evidence and remaining boundaries |
|---|---|
| 0. Baseline | [Benchmark matrix](performance.md) covers native Rust, C, V8 and Wasmtime. Other transpilers have no head-to-head result yet. |
| 1. Control | 177 scalar exports with 96 cases each against V8. Explicit continuations handle nested calls, tail calls and multiple results. |
| 2. State | Generated zlib decompression, indirect calls, passive segments and [17,240 Wasmtime comparisons](differential.md) across four seeds. |
| 3. Isolation | Abort-profile trap tests, fuel, cooperative cancellation, worker futures and a process watchdog. Hosts must bound external work. |
| 4. WASI | [Preview 1 capabilities](wasi.md), private files and copy-on-write WASI snapshots. SDK 35 builds pinned zlib, Lua and SQLite sources. No full POSIX environment or full upstream language test suites. |
| 5. Performance | Constant folding, leaf substitution, hot function profiles, LLVM PGO, body reuse, explicit export selection, packed data, packed lane arithmetic, opt-in SSE2 or NEON and sharded builds. Results vary by kernel. |
| 6. Scale | [QuickJS, MicroPython and SQLite](workloads.md) run source or queries. Graphviz coverage is limited to selected exports. |
| 7. Recipes | [Build recipes](build.md), lock checking, explicit files for packaging and offline guest tests. Build commands run with the builder's permissions. |
| 8. Bindings | Clang declarations and explicit handle policies. The [SQLite example](../recipes/sqlite-memory) combines generated ownership and a handwritten VFS and SQL API. The [SDK job](https://github.com/mkusaka/igata/actions/runs/52561230490/job/162628874130) passed. |
| 9. Proposals | [Runtime tests](runtime.md) cover SIMD, memory64, modern EH and a GC subset. Component validation and core extraction are optional. Guest threads, shared memory, component linking, WASI Preview 2 and stack switching remain open. |
| 10. Large inputs | [CPython Unicode and GoogleSQL allocator](workloads.md) ran as selected exports. Interpreter initialization and SQL evaluation in those two engines remain open. |
| 11. Maintenance | [Scheduled revision reports](build-monitor.md) and [manual provenance](provenance.md). No release or attestation was published as part of development. |
| 12. Experiments | [SpiderMonkey value ABI](spidermonkey.md), [v86 CPU helpers](linux.md) and [llama.cpp memory ABI](llama.md). No SpiderMonkey VM initialization, Linux boot or inference. |

## Decisions from failed runs

- Large functions exhausted memory even with file splitting. Smaller dispatch fragments inside one function and separate Cargo packages let MicroPython execute a generator and catch a Python exception. QuickJS needed a low-memory build of one large group on the development machine.
- Thousands of static data initializers overwhelmed rustc on GoogleSQL. Packing bytes and looping over adjacent constant offsets made the allocator-only crate build. A regression covers overlapping offsets, passive indices and a zero-length segment at the memory boundary.
- Some older C++ guests contain legacy exception handlers. The validator checks pruned functions too. The compiler rejects live legacy handlers before lowering. The single-thread llama.cpp experiment can therefore select allocation helpers without silently dropping reachable exceptions.
- Simultaneous nested Ohm builds can exceed memory. Use `cargo +ohm test --locked -j1 -- --test-threads=1` on a constrained host. The CI workflow uses upstream Cargo, mold on GNU/Linux and separate InstaBox lanes for verification, guests, SDK builds and portability. Cross-target checks verify compilation only.
