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

## Opting into typed table forwarding

For a core module, `igata compile INPUT -o OUTPUT --forward-invoke invoke_iii`
routes that specific `env` function import through the current slot in
table zero. Repeat the option for other imports, or list their field names
in `Options::forward_invoke`. With no option, these imports still go to the
host. Enabling forwarding replaces host import validation and execution
for the selected function, so opt in only for known wrappers.

The first argument is an i32 table index. The suffix gives the result
type followed by the remaining argument types. Direct scalar codes are `i`
(i32), `f` (f32), `d` (f64) and `v` (no result). The compiler requires
an unshared 32-bit funcref table at index zero and an unambiguous target
signature. The caller and target share fuel and stack limits. A forwarded
call charges one fuel unit before looking up the slot, then dispatches
as a tail call. Null slots, out-of-range indices and mismatched signatures
trap. A changed table entry takes effect on the next call.

A suffix containing `j` describes the Emscripten convention for passing
64-bit integers across a 32-bit JavaScript ABI. Each such argument occupies
two i32 slots and the immediate return slot of a `j` result holds the low
word. The compiler requires a matching, guest-defined `dynCall_*` export
with the same lowered signature as the import. It tail-calls that export
with all the arguments, including the table index. The guest handles
reconstruction and any high-result storage. Selecting public entry points
can hide this export while keeping its implementation reachable.

This covers the normal typed call path. JavaScript can coerce arguments
or ignore extra ones. In particular the upstream `invoke_iii` accepted
a zero-argument function in a small probe, while the typed path rejects
it. This option does not implement JS exception handling or Emscripten
stack restoration. Full DuckDB SQL execution also
depends on the other loader and host bindings listed above.

## Linked-slot reference

The combined capture in [DuckDB loader inventory](duckdb.md#linked-function-table-inventory)
also records direct-wrapper table indices. It omits the extra feature
probe and otherwise confirms the earlier call totals. The distinction
between initial and appended slots is:

| Phase | Direct wrapper calls to initial slots | Calls to GOT-labelled appended slots | Distinct initial slots |
| --- | ---: | ---: | ---: |
| Worker initialization | 501 | 0 | 78 |
| Connection | 429,111 | 2 | 1,318 |
| First query | 9,907 | 0 | 971 |
| Disconnect | 35 | 0 | 10 |

During the connection, slot 69,377 was labelled
`duckdb_web_fs_get_default_data_protocol` and called once via `invoke_i`
(no arguments, i32 result). Slot 69,376 was labelled
`duckdb_web_test_platform_feature` and called once via `invoke_ii`
(one i32 argument, i32 result). These observed signatures fit the two
existing typed [host callback forms](table-callbacks.md). This does not
establish their host implementation or the complete indirect call
inventory. In particular, no direct invoke wrapper used an appended
guest-export slot, but other guest indirect-call paths were not traced.
Their initial and appended identities still must be respected.
