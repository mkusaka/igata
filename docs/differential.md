# Stateful differential testing

The standard Rust tests compare generated modules with V8. An additional offline harness runs the same stateful guest in Wasmtime and Igata. The Python package is a test dependency only. Follow the [benchmark environment setup](performance.md#native-c-v8-and-wasmtime) to install it.

```sh
export RUSTUP_TOOLCHAIN=ohm
cargo build --locked
python3 scripts/differential.py
IGATA_SEED=0xffffffff IGATA_CASES=4096 python3 scripts/differential.py
IGATA_DIFF_MATRIX=1 python3 scripts/differential.py
```

Set `IGATA_BIN` to test a specific compiler executable. `IGATA_CASES` sets the number of random operations, in addition to fixed probes. All operations share one instance. Each invocation checks its return value or precise trap kind, the mutable global and the length of the host effect trace. Host callbacks append their arguments to the trace, write one byte into guest memory and return a wrapping sum. The harness compares the complete trace, checks every memory byte every 128 invocations and at completion, and probes table entries using indirect calls.

By default the generated crate runs in debug mode. The matrix option adds
four fresh translations using the fast-build, balanced, speed and size
profiles, each built in release mode. All five guests replay the same
Wasmtime trace. The report lists the profiles only after every replay
passes. Counts describe one trace, independent of the number of builds.

The [Ubuntu workflow](../.github/workflows/differential.yml) runs the
matrix when the harness changes or on manual dispatch. It uses a
hash-pinned Linux x86-64 Wasmtime wheel. Separate steps run the
[comparison benchmark](performance.md#native-c-v8-and-wasmtime) and
check LLVM pass reporting without uploading raw build diagnostics.

The sequence includes overlapping copies, memory growth, unaligned loads and stores, conditional loops, table initialization and clearing, and calls with null, mismatched or out-of-range targets. It drops data and element segments twice before testing zero-length and nonzero-length initialization. Several calls trap after earlier host effects. Continuing with the same instance tests recovery and persistence of those effects.

The current sequence adds a final indirect call through each of the six
table slots to cover changes since the last periodic probe. These six
calls were added after the measurements below.

Four local runs with Wasmtime 51.0.0, Ohm and mold produced the following counts. The report includes the input module digest to help reproduce a failure.

| Seed | Calls | Host callbacks | Matching traps |
|---:|---:|---:|---:|
| 6778 | 4,310 | 334 | 1,881 |
| 0 | 4,310 | 331 | 1,961 |
| 4294967295 | 4,310 | 342 | 1,998 |
| 20261230 | 4,310 | 325 | 1,894 |
| Total | 17,240 | 1,332 | 7,734 |

All observed values matched, including seven trap categories. These tests vary inputs and operation order within one guest. They do not measure coverage over arbitrary Wasm modules.
