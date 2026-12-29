# StarlingMonkey embedding experiment

Run `bash scripts/spidermonkey.sh` with Node.js, Bash, curl, tar, sha256sum, Cargo and mold. The experiment uses the unmodified SpiderMonkey-based StarlingMonkey embedding shipped in [ComponentizeJS 0.25.1](https://www.npmjs.com/package/@bytecodealliance/componentize-js/v/0.25.1). The script verifies the npm archive before extracting one member, then verifies the Wasm file separately. No npm scripts run. For offline testing, put the pinned `starlingmonkey.wasm` in `IGATA_WORKLOAD_DIR`. Set `IGATA_BIN` to use a prebuilt compiler.

## Results

Igata inspected a 9,864,607-byte core module containing 12,060 functions, 81 imports and 37 initial pages. The generated Rust guest passed 3,072 comparisons against Node's native Wasm implementation. The harness calls three existing Core ABI sample functions with the same argument slots and compares both the return code and all eight bytes of the result slot. The integer case includes tagged results. Floating-point cases include negative zero and values that distinguish f32 rounding from f64. Six additional calls check missing-argument and out-of-bounds traps. Any host call during these samples fails the test.

## Scope and tradeoffs

Selecting `coreabi_sample_i32`, `coreabi_sample_f32` and `coreabi_sample_f64` together produced a guest project of about 1.8 MiB. Separate trials selecting just `check_init` or just `cabi_realloc` each produced about 132 MiB before Rust compilation. Both reach indirect calls. Igata retains every function with a compatible signature when the target may come from the host.

This experiment exercises the embedding's value ABI. It does not initialize SpiderMonkey, evaluate JavaScript, supply a WASI Preview 2 environment or measure engine throughput. The larger generated projects were inspected for size only. A full engine test would need host bindings, component initialization and a larger build budget.
