# StarlingMonkey embedding experiment

Run `bash scripts/spidermonkey.sh` with Node.js, Bash, curl, tar, sha256sum, Cargo and mold. The experiment uses the unmodified SpiderMonkey-based StarlingMonkey embedding shipped in [ComponentizeJS 0.25.1](https://www.npmjs.com/package/@bytecodealliance/componentize-js/v/0.25.1). The script verifies the npm archive before extracting one member, then verifies the Wasm file separately. No npm scripts run. For offline testing, put the pinned `starlingmonkey.wasm` in `IGATA_WORKLOAD_DIR`. Set `IGATA_BIN` to use a prebuilt compiler.

## Results

Igata inspected a 9,864,607-byte core module containing 12,060 functions, 81 imports and 37 initial pages. The generated Rust guest passed 3,072 comparisons against Node's native Wasm implementation. The harness calls three existing Core ABI sample functions with the same argument slots and compares both the return code and all eight bytes of the result slot. The integer case includes tagged results. Floating-point cases include negative zero and values that distinguish f32 rounding from f64. Six additional calls check missing-argument and out-of-bounds traps. Any host call during these samples fails the test.

## Scope and tradeoffs

Selecting `coreabi_sample_i32`, `coreabi_sample_f32` and `coreabi_sample_f64` together produced a guest project of about 1.8 MiB. Separate trials selecting just `check_init` or just `cabi_realloc` each produced about 132 MiB before Rust compilation. Both reach indirect calls. Igata retains every function with a compatible signature when the target may come from the host.

## JavaScript execution

Run `RUSTUP_TOOLCHAIN=ohm bash scripts/engine.sh` to compile the engine
and invoke its initialization path. The host supplies [JavaScript](../scripts/workloads/engine.js)
that round-trips JSON, catches a syntax error, constructs a Map, iterates
through a generator and reduces the results. The test checks initialization
and the guest message `SpiderMonkey 42`. The engine passed in the
[InstaBox CI run](https://github.com/mkusaka/igata/actions/runs/52591317105).
This test exercises initialization-time execution, with no browser DOM.
