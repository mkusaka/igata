# DuckDB-Wasm ABI probe

This exploratory probe checks the official DuckDB-Wasm 1.32.0 npm MVP module
and attempts to generate Rust for its feature flags export. Compatibility
with this package has yet to be verified end to end.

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
the sole member `package/dist/duckdb-mvp.wasm`. It uses Node's built-in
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
