# Engineering plan

Igata translates validated Wasm to native Rust source. No wasm2rs dependency, embedded interpreter or JIT. Keep parsing and specification validation separate from our lowering, optimizations and code emission. Favor portable, checked code over unchecked pointers. Keep build tools away from downstream consumers.

| Stage | Acceptance evidence |
|---|---|
| 0. Baseline | Compare emitted size, compile time, RSS and throughput against native C, Wasmtime and other translators on identical inputs |
| 1. Control flow | Differential scalar, branch and multi-value tests |
| 2. State | Memory, indirect calls and zlib |
| 3. Isolation | Traps, enforced budgets and cancellation, including abort builds |
| 4. WASI | Lua and SQLite upstream tests |
| 5. Performance | Track cold build and runtime on fixed workloads |
| 6. Scale | QuickJS and Graphviz |
| 7. Recipes | Locked source to crate automation |
| 8. Bindings | Ownership-aware SQLite API |
| 9. Proposals | SIMD, memory64, EH, threads, GC and components checked independently |
| 10. Large guests | CPython and GoogleSQL |
| 11. Maintenance | Automated upstream change detection and provenance |
| 12. Experiments | SpiderMonkey, Linux and llama.cpp |

Each row is a goal, not a compatibility claim. Record measured outcomes separately. Never treat an unsupported instruction as a no-op.
