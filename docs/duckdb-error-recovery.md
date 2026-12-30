# DuckDB-Wasm reference error recovery

Run this opt-in probe against the checksum-pinned DuckDB-Wasm 1.32.0
archive.

```sh
node scripts/workloads/duckdb-reference.cjs --check-error-recovery duckdb-wasm-1.32.0.tgz
```

The official worker executes an intentional SQL error and then the usual
sum query on the same connection. The probe observes one numeric throw
from the C++ throw trampoline. The worker reports a JavaScript
`ReferenceError` because its invoke wrapper calls an undefined
`_setThrew` binding. The sum query still succeeds afterward and returns
an Arrow file.

The probe forwards the thrown value unchanged. It does not install a
fallback binding or exercise exception handling in translated Rust.
The observation applies to this pinned worker and error path. See the
[DuckDB-Wasm reference probe](duckdb.md) for the successful query checks.
