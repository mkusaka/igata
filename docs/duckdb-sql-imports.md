# DuckDB-Wasm SQL import calls

Run the official worker with the optional call inventory against the pinned
DuckDB-Wasm 1.32.0 archive.

```sh
node scripts/workloads/duckdb-reference.cjs --trace-import-calls duckdb-wasm-1.32.0.tgz
```

The inventory wraps direct function imports of the main streamed MVP module
and forwards each call to the official worker's original binding. Each phase
prints a JSON record of qualified import names and counts, ordered by first
call. The trace records neither arguments nor return values. The reference
still checks the SQL result and Arrow file signature.

The opt-in run calls the feature export immediately after native Wasm
instantiation, before handing the instance to the Emscripten loader for
post-instantiation initialization. The export returned 16. The regular
reference command leaves this extra call out.

| Phase | Direct calls | Distinct imports | Calls to `env.invoke_*` |
| --- | ---: | ---: | ---: |
| Core start | 0 | 0 | 0 |
| Feature export | 1 | 1 | 0 |
| Worker initialization | 544 | 22 | 501 |
| First connection | 429,136 | 51 | 429,113 |
| First SQL query | 9,908 | 67 | 9,907 |
| Disconnect | 37 | 7 | 35 |

The feature export called only `env.duckdb_web_test_platform_feature`.
Instantiating the module still requires valid imported globals, memory, and
table bindings.

The worker initialization called `wasi_snapshot_preview1.environ_sizes_get`
and `wasi_snapshot_preview1.environ_get` before the Emscripten dispatch
wrappers. It also called `env._emscripten_get_progname` and the nine
`env._embind_register_*` hooks for void, bool, integer, bigint, float,
standard strings, wide strings, Emval, and memory views.

The first connection also called `wasi_snapshot_preview1.random_get`,
`env.emscripten_get_heap_max`, `env._emscripten_memcpy_js`,
`env._emscripten_get_now_is_monotonic`, `env.emscripten_date_now`, and
`env.__cxa_uncaught_exceptions`. The first SQL query called
`env.emscripten_date_now` once alongside its dispatch calls.

The observed startup, connection, and first query used 72 distinct
`env.invoke_*` signatures. The official worker uses these wrappers to call
back into the guest through the function table and handle stack and exception
state. Reproducing that execution in a translated guest requires typed
guest reentry and the observed host services.

The counts cover one query and the loader shipped in the pinned archive.
They omit indirect JavaScript callbacks through loader-generated GOT
trampolines, import values, and the calls the loader makes directly to
guest exports for relocation and constructors. The inventory therefore
does not describe the full loader contract or establish SQL support in a
translated guest. See the [ABI probe and official SQL reference](duckdb.md).
