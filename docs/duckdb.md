# DuckDB-Wasm ABI probe

The default probe checks the official DuckDB-Wasm 1.32.0 npm MVP module
and generates Rust for the feature flags export. Use `--run-feature` to
execute the export or `--run-relocations` to also compare linear memory
with the official worker. SQL execution in generated Rust is still open.

The [ABI workflow](../.github/workflows/duckdb.yml) checks this probe on
changes to its script or on manual dispatch. It runs separately from the
upstream SQLite tests, which use SQLLogicTest data without the DuckDB engine.

Supply a local copy of the [official npm tarball](https://registry.npmjs.org/@duckdb/duckdb-wasm/-/duckdb-wasm-1.32.0.tgz).
From the repository root, build Igata and run the probe with Bash, Node.js,
and tar. Set `IGATA_BIN` to use an existing executable.

```sh
cargo build --locked --bin igata
bash scripts/duckdb-wasm-abi.sh duckdb-wasm-1.32.0.tgz
```

The script verifies the archive against its pinned SHA-512 before reading
the Wasm member `package/dist/duckdb-mvp.wasm`. It uses Node's built-in
WebAssembly API to count imports and exports and check for the expected
function export. It then runs `igata compile --entry duckdb_web_get_feature_flags`
and reports both statuses. Temporary files and generated Rust are removed
at exit. The script requires no npm packages or install hooks.

The [upstream export list](https://github.com/duckdb/duckdb-wasm/blob/v1.32.0/lib/base_exported_list.txt)
includes the feature flags function. The
[upstream build](https://github.com/duckdb/duckdb-wasm/blob/v1.32.0/lib/CMakeLists.txt)
uses Emscripten and supports dynamic linking. Its feature flags function
calls a [host runtime hook](https://github.com/duckdb/duckdb-wasm/blob/v1.32.0/lib/js-stubs.js).
Generating Rust for that entry does not instantiate the module, run the
Emscripten loader or execute a SQL query. The import and export report is an
input to investigating those compatibility requirements.

## Strict feature call

Add `--run-feature` after the script name to opt into an offline Cargo
test of the generated guest. To run the same check through the manual
workflow, enable **Require strict invocation of the feature export**.
Pushes matching the workflow paths also run this test. The test checks the
`env.duckdb_web_test_platform_feature` signature and accepts only a single
call with argument `1` on each fresh instance. The
[tagged feature enum](https://github.com/duckdb/duckdb-wasm/blob/v1.32.0/lib/include/duckdb/web/config.h)
and [MVP build flags](https://github.com/duckdb/duckdb-wasm/blob/v1.32.0/scripts/wasm_build_lib.sh)
give expected results of `0` and `16` for callback responses `0` and `1`.

For the pinned module, the feature probe first runs the official worker
and records the global values and table length supplied at instantiation.
The temporary binding list is keyed by kind, namespace and import name.
The Rust host reads these initial values before applying active segments.
It checks the guest memory size against the observed loader input.
Unrecognized imports trap if used. Imported tags are rejected.

The core start runs in the generated guest. The initial table has 42,171
slots, one more than the declared minimum, so the active element segment
fits at offset one. The feature probe does not reproduce later Emscripten
relocations or run its exported constructors. Binding capture runs the
SQL assertion and Arrow file signature check in the official worker.
This mode has no translated SQL result to compare.

On Linux x86-64 with Rust 1.101.0 and the compiler at `eb1ecb82`,
the generated guest passed both callback cases. With only this export
selected and no crate splitting, batching 30,718 literal global initializers
reduced the generated root file from 4,175,403 bytes to 1,564,539 bytes.
The input Wasm, global values and their order were unchanged.

## Data relocations

Run `bash scripts/duckdb-wasm-abi.sh --run-relocations duckdb-wasm-1.32.0.tgz`
to include the exported `__wasm_apply_data_relocs` function. Matching
pushes run this mode. For a manual run, select **Compare relocated guest
memory with the official worker**. This also checks the feature export,
so enabling both options still requires only one guest build. The official
worker saves the full 16 MiB linear memory immediately before and after
the call. For the pinned module, 57,730 bytes change. The harness keeps
both images in the temporary build directory and uses them only for
comparison.

This mode also validates the Arrow file captured from the official worker.
The offline Rust test checks the signed Int32 field named `total` and its
single non-null value of 42. It exercises the packed response decoder
with a synthetic guest memory buffer containing those captured bytes.
To capture just the Arrow file for inspection, run
`node scripts/workloads/duckdb-reference.cjs --capture-arrow FILE duckdb-wasm-1.32.0.tgz`.
The SQL text is shared in `scripts/workloads/duckdb-sum.sql`.

The relocation test also runs the query driver against a simulated guest.
It checks the connection handle, allocation size, SQL bytes and call order.
The driver reads the Arrow result before clearing the response, then frees
the request and disconnects even when the value is wrong. This test uses
the official Arrow bytes and a corrupted copy. It does not execute SQL
in the translated guest. Cleanup following an earlier acquisition or
guest invocation failure is not covered by that corrupt-response case.
Add independent failures after connection, request allocation and query
invocation, and verify releases of only the resources actually acquired
before treating this test driver as a general connection lifecycle.

A fresh generated instance runs core start with the initial loader inputs.
The harness checks its memory against the first image, applies the observed
link-time values of 285 imported globals and grows the table to its observed
length. It then invokes the guest relocation code and compares every byte
against the second image. The appended table slots remain null. This check
does not exercise constructors or SQL in generated Rust.

On Linux x86-64 with Rust 1.101.0, both memory comparisons and the feature
checks passed. For this two-export build, grouping repeated i32 stores and
global updates reduced the combined size of the four generated `part*.rs`
files from 17,309,576 bytes at `7ab84f2d` to 3,776,026 bytes. This excludes
the runtime, root file and data segments.

## Query ABI check

Run `bash scripts/duckdb-wasm-abi.sh --query-abi duckdb-wasm-1.32.0.tgz`
to check the SQL entrypoints on the same pinned archive. This mode needs
Node.js and tar and runs without an Igata build. It checks the raw Wasm
signatures of open, connect, query-by-buffer, clear-response and disconnect
and verifies that the module has one linear memory. It also reports whether
the core start function and dynamic-linking metadata are present.

The [upstream API](https://github.com/duckdb/duckdb-wasm/blob/v1.32.0/lib/src/webdb_api.cc)
takes a caller-provided response address, a connection handle, a SQL buffer
address and a byte count for query-by-buffer. The [packed response](https://github.com/duckdb/duckdb-wasm/blob/v1.32.0/lib/include/duckdb/web/utils/wasm_response.h)
occupies 24 bytes as three little-endian doubles holding the status, data
address and byte count. The [upstream binding](https://github.com/duckdb/duckdb-wasm/blob/v1.32.0/packages/duckdb-wasm/src/bindings/runtime.ts)
reads those fields from guest memory. A caller must copy the Arrow IPC
result before clearing its guest-owned buffer. The signature check does
not initialize the Emscripten runtime or execute SQL.

## Official SQL reference

Run `node scripts/workloads/duckdb-reference.cjs duckdb-wasm-1.32.0.tgz`
or enable **Run the official DuckDB-Wasm SQL reference** in the manual
workflow. This check loads the pinned browser worker and MVP Wasm from
the verified archive in Node. It supplies the module bytes through an
in-memory fetch handler. SQL raises an error unless the sum of 10, 11 and
21 equals 42. The driver checks the Arrow file signature on the response.

The reference passed locally with 1.32.0. The query ABI probe found all
five signatures and one memory. The module has a core start function and
a dynamic linking section. Its imports include 285 globals across
`env`, `GOT.func` and `GOT.mem`. Executing this reference exercises the
upstream loader. Executing SQL in a translated Rust guest remains open.

Use the optional import trace to see what the official loader supplies when
WebAssembly reads an import and what the binding holds after initialization.
The reference still checks the SQL result and Arrow file signature.

```sh
node scripts/workloads/duckdb-reference.cjs --trace-imports duckdb-wasm-1.32.0.tgz
```

The pinned worker supplied a 256-page memory and a table that grew from
42,171 to 69,632 entries during initialization. All 279 `GOT.func` globals
changed, and `GOT.mem.__heap_base` changed from zero to 3,570,224. The dynamic
linking metadata describes how much memory and table space to reserve and
their required alignment. The loader chooses the actual offsets and
resolves the symbols. See the
[WebAssembly dynamic linking conventions](https://github.com/WebAssembly/tool-conventions/blob/main/DynamicLinking.md).

## Linked function table inventory

The loader adds function slots that are not part of the initial active
element segments. A null-filled table growth preserves its size but not
the identities of those functions. Use the official worker to capture
the linked table immediately before data relocation:

```sh
node scripts/workloads/duckdb-reference.cjs --capture-table TABLE.json duckdb-wasm-1.32.0.tgz
node --test scripts/workloads/test-duckdb-table-map.cjs
```

For a combined loader fixture without the two full-memory snapshots, use
`--capture-linking DIR` with a fresh directory. One reference execution
writes initial and linked import bindings, the table inventory, distinct
direct invoke wrapper names and table-index counts by phase, and the
official Arrow response. The combined mode does not make the optional
feature-export call. Direct invoke table-index counts must sum to the
corresponding import call count in every phase; they exclude indirect
callbacks that do not pass through those wrappers. No other direct import
argument is recorded and no capture file is overwritten.

Per reference run, the import inventory is decoded from the pinned MVP
input and checked against the instantiated engine, avoiding a second native
module compilation just to enumerate imports. The capture scans the validated
binary's export section for original Wasm
function indices. It matches actual table function identity to the native
instance's exports, retains aliases with identical indices, and records
ambiguous identities separately. A non-export-matched GOT-labelled slot
records its imported names but **not** an inferred host signature or
behavior. Other unidentified slots are reported as unknown. The initial
size, linked size, counts, null entries and any GOT references to initial
slots are explicit. The report uses the fixed public archive and the
worker still has to complete its SQL check successfully. A file left by
a failed check is not an acceptance result.

This is reference-side instrumentation, not generated guest table
installation. Validate indices, types, quotas, callback behavior, and
the actual constructors in the translated Rust guest before treating
the table as a compatible loader implementation.

A local Linux x86-64 run using Node 24.24.0 at source revision
`80a9c26` completed the combined capture and SQL assertion successfully.
The reference table grew from 42,171 to 69,632 entries. Every appended
slot was non-null: 27,184 matched an original Wasm function index by
export identity, and 277 were GOT-labelled without a guest export
identity. There were zero ambiguous or unknown entries and no GOT
references to initial slots. The 279 GOT function globals name 277
distinct slots because two pairs of symbols share a slot.

The combined mode reported 501 direct invoke calls during initialization,
429,113 on connection, 9,907 during the query and 35 on disconnection.
Only two of these direct wrapper calls used GOT-labelled appended slots,
both during connection. The captured Arrow output was 482 bytes; the
standalone Rust decoder and its two related response/cleanup tests all
passed on that reference. This was one capture (4.483 s elapsed; maximum
child RSS 488,596 KiB), not a controlled performance comparison.
The relocation command with full memory snapshots was not rerun with
this observer revision. Generated Rust constructors and real SQL are
still not verified.

## Constructor replay

For the pinned archive, capture the official worker immediately before
and after `__wasm_call_ctors`, then derive a checked loader fixture:

```sh
mkdir new-constructor-capture
node scripts/workloads/duckdb-reference.cjs --capture-constructors new-constructor-capture duckdb-wasm-1.32.0.tgz
node scripts/workloads/duckdb-link-fixture.cjs duckdb-wasm-1.32.0.tgz new-constructor-capture
node --test scripts/workloads/test-duckdb-table-map.cjs scripts/workloads/test-duckdb-link-fixture.cjs
```

The constructor-only phase separates direct imports from other worker
initialization. It observes 544 calls: 501 through ten scalar invoke
wrappers, all targeting initial table indices, and 43 direct non-invoke
host calls using twelve names. The checked fixture distinguishes 27,184
appended guest function indices from 277 GOT-labelled slots. It rejects
unknown or ambiguous identities and constructor wrapper counts that do
not match the recorded initial slots. Loader binding order and values
are compared to the official instance.

A minimal constructor host registers observed bounded Embind type
metadata and supplies the pinned worker's static program name and
WASI environment. It deliberately does not implement general JS/Embind
object conversion, filesystem access, or unobserved calls. Unsupported
calls fail explicitly. `test-duckdb-constructor-host.sh` translates and
executes a small independent guest to check these host services and
unknown-call rejection. A local ordinary Rust 1.101.0 run returned eight
passed, zero failed, including the six bounded host/fixture unit tests
and two adapter tests; Node fixture tests returned eight passed.

On Linux x86-64, the updated official worker capture returned exit 0 in
4.337 s with 485,624 KiB maximum child RSS. Both constructor memory
snapshots are 16,777,216 bytes; 7,371 bytes changed. The pre-constructor
snapshot also matches the earlier relocated-memory capture. The linked,
pre- and post-constructor imported bindings (287 rows) are identical,
SHA-256 `4b77b7e5f8f7609828d8cc1decf7d2fe73ce3ca93425350f02de81bf436a606d`.
The before and after memory SHA-256 values are respectively
`514070325ebdb61938fec8cebe0c6785d1ca6d364587c2a5e82c0c4a95ef8129`
and `a75394070831ea8c784d96f44e7323b90a29b545621d19b9db3c6c10cc3a1c58`.
These are reference observations, not measurements of translated Rust.

Use the actual generated test, independently of the small adapter test:

```sh
bash scripts/duckdb-wasm-abi.sh --run-constructors duckdb-wasm-1.32.0.tgz
```

It translates relocation and constructor entry points with the ten
observed wrappers, restores all checked guest function identities and
linked imported binding values, executes both exports, and compares the
before/after memory, imported globals, table size and memory size, and
direct host-call counts. The snapshots are only assertion inputs; they
are never written into guest memory. GOT-labelled slots without a
validated host implementation remain null. No host result is invented
for an unsupported call.

Using the same compiler source as `93bfdeb` and binary SHA-256
`8d5c500ec53674a4f218f16179daf69f5938ce52e4e7a5e41cd8eb32e88691d7`,
the local generation-only test completed in 30.974 s, maximum
child RSS 132,020 KiB, 2,047 files and 378,968,890 bytes, split over 256
crate groups. Separately, the full constructor test harness type-checked
against a small split-generated crate with the same generated public API
(`cargo check --test duckdb-constructors`, 0.79 s, exit 0). The full
generated Cargo build and actual DuckDB constructor equivalence test
were not run locally because the available
workspace could not safely accommodate another large build. The separate
`constructors` job in the existing DuckDB workflow exercises the large
probe using a GitHub-hosted runner. Its result is not inferred from
emission, the small adapter test, or the official worker's success.
The actual generated open/connect/query/Arrow lifecycle, including GOT
callbacks and other host functions, remains a separate unfinished task.

The initial scoped Hosted [constructor job](https://github.com/mkusaka/igata/actions/runs/52976716608/job/164025663921)
failed after 33m 46s. Its public annotation reports exit 101 in the
combined generation/build/execute step. The inspect job succeeded.
Attempts to retrieve the complete authorized job log timed out, and the
public log view is sign-in gated. This identifies no specific compiler,
linker or runtime failure, and the actual constructor remains unverified.
The subsequent diagnostic arrangement keeps the same pinned input,
constructor comparison, forward wrappers and generated test, but
separates reference capture and source emission, Cargo compile/link
(`--no-run`) and execution of the exact hashed test binary. The last
stage requires the actual named constructor test and all six additional
checks to pass, not just an executable exit or successful compilation.
Compact phase, resource, error and test receipts are uploaded separately
from raw Cargo diagnostics, including failing stage exit statuses.

The diagnostic stage runner itself passed on a small actual generated
split SQL-host fixture: compile/link 2.28 s, zero compiler errors,
185,768 KiB maximum child RSS, exact selected executable checked, and
eight actual tests passed (zero failures). See
[the small stage receipt](duckdb-diagnostics/initial-small-stage.json).
That is an independent orchestration regression, not a reproduction of
the unknown large-guest failure. No constructor fixture, generated
behavior or acceptance requirement was weakened to get a passing test.
The [full diagnostic job](https://github.com/mkusaka/igata/actions/runs/52983607918/job/164048531772) subsequently failed specifically during compile/link. Reference capture and source emission succeeded; the actual constructor test was not executed. Cargo returned 101 after 2270.516 s with one error (`linking with cc failed: exit status: 1`) and maximum child RSS 15,014,748 KiB. The old compact error renderer truncated the long linker command before its diagnostic tail; the selected linker and exact linker reason are unconfirmed, and RSS is not proof of an OOM. See [large link failure evidence](duckdb-diagnostics/large-link-failure.json).

The next isolated Hosted variant retains the same pinned input, balanced generated source, split count and constructor comparison. It explicitly selects the existing Linux mold linker with `--thread-count=1` as a resource-bounded diagnostic (not a claimed root-cause fix). The runner now preserves both head and tail of long structured error messages, optional readable host/cgroup memory evidence and the exact test binary digest, and reports the linker `.comment` section when available. On a distinct actual small three-group constructor-host fixture, the local new diagnostic compiled/linked in 2.572 s, confirmed mold 3.1.0 in the binary, and executed all eight tests successfully; four synthetic parser controls passed. The previous large Hosted runner installed a different mold version (2.30.0); this small test is not large-link proof. See [single-thread link small receipt](duckdb-diagnostics/serial-mold-small-stage.json). The large constructor execution and SQL stage remain pending.

The [actual serial-mold Hosted failure](duckdb-diagnostics/serial-mold-hosted-failure.json)
identified the precise linker issue: generated group240/f9644 had an
`R_X86_64_GOTPCREL` reference to `core::panicking::panic_bounds_check`
with displacement 2,147,486,789 outside the signed 32-bit range. Cargo
exited 101 after link; cgroup OOM and OOM-kill deltas were both zero.
Reference construction and generated source succeeded; no giant constructor
test was executed. This is not a memory-limit diagnosis.

The [actual isolated small large-code-model test](duckdb-diagnostics/large-model-small-stage.json)
used the identical prior split emitted guest, explicit single-threaded
mold and `-C code-model=large` on all generated Cargo units on Linux
x86_64 with installed Rust 1.101.0. Actual `readelf -rW` observations
changed all 86 panic-bounds references from displacement-limited
`R_X86_64_GOTPCREL` to `R_X86_64_GOT64`, with zero old-form references
in those generated archives. The tiny link and unchanged eight actual
test assertions passed; the binary comment confirms mold 3.1.0. A prior
attempt stopped before compilation due to a redundant named Rustup
download triggering the workspace resource guard; it is a separate
unverified setup interruption, not a linker result.

The next scoped Hosted variant checks the actual ordinary and large
code-model tiny generated ELF archives and eight test assertions on the
same Hosted toolchain before running the identical large constructor
oracle with the large code model. This changes only the isolated generated
constructor build flags, not default compiler/runtime code generation.
The previous Hosted mold was 2.30.0, distinct from the local 3.1.0;
sysroot and other relocations or binary size may still block the giant
link. Actual giant link and constructor equivalence remain unverified.

## Checking the query entry points

The ABI workflow runs the query signature check. The two Cargo checks
below are separate local commands.

Run `bash scripts/duckdb-wasm-abi.sh --check-query duckdb-wasm-1.32.0.tgz`
to verify the query ABI, translate nine entry points and run an offline
Cargo check with one build job. The selection includes data relocations,
constructors, allocation and release, opening the database, connecting,
executing a query, releasing the response and disconnecting. The probe
removes its temporary Cargo project on exit.

See the [SQL import inventory](duckdb-sql-imports.md) for the host calls
observed in the official worker.

The compiler at `eb1ecb82` emitted 394,627,436 bytes of Rust for the
256-way split. Type checking does not exercise the loader or run SQL.

Use `--check-forwarded-query` to run the same translation and type check
with the wrappers observed by the official SQL reference. This variant
records the distinct direct `env.invoke_*` names in temporary storage and
passes one `--forward-invoke` option per name. The local reference exercised
72 wrapper names. Of these, 25 take the scalar table path and 47 use a
guest `dynCall_*` export. This set is specific to the reference workload.
An unobserved import still goes through the host interface.
