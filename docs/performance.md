# Performance experiments

## Repeatable offline matrix

Use Rust, Cargo, Python 3 and the Linux GNU linker configuration from this checkout. Populate the Cargo cache with the locked dependencies before disconnecting. Run these commands from the repository root.

```sh
# Local measurements with Ohm
RUSTUP_TOOLCHAIN=ohm bash scripts/perf.sh > perf.jsonl

# CI measurements with standard Cargo and two selected profiles
bash scripts/perf.sh balanced speed > perf.jsonl
```

The script defaults to one Cargo build job, a release compiler, and one fresh guest build per profile. Set `IGATA_BIN` to an existing compiler to avoid rebuilding it. Set `IGATA_SAMPLES` and `IGATA_ITERATIONS` to adjust the default 101 samples of 50,000 iterations. A sample is a whole loop. Timings per iteration divide that duration by its trip count. Generated and native implementations alternate order. Three untimed-for-reporting samples warm up each pair.

The report contains one JSON object per profile. Record its Git revision separately. It includes the toolchain, architecture, WAT input size, emitted Rust size before the harness is added, executable size including the harness, initialization time, generation and regeneration wall time, fresh and unchanged Cargo build wall time, and peak RSS for each subprocess. Python uses `wait4`. On Linux this peak is the largest individual resident set in the process tree. Summing simultaneous resident sets would measure a different quantity. Fresh targets may benefit from warm filesystem caches. Regeneration includes parsing and code generation even if every output file stays unchanged.

| Kernel | What it exercises | Correctness oracle |
|---|---|---|
| mix | Loop-carried rotate, XOR, wrapping multiply | Same arithmetic in native Rust |
| ring | Indexed reads and writes to 4,096 words in linear memory | Native ring, plus every final word |
| calls | One tiny Wasm function call per loop iteration | Equivalent arithmetic in a native loop, subject to inlining |

Every warm-up and timed result must equal the native reference. Nearest-rank p50, p95 and p99 are calculated independently. The median ratio is generated divided by native. The comparison includes export entry overhead and fuel accounting for the generated loop. Native Rust shares the guest's release profile. Compare absolute times too, as the native reference changes with the optimization level.

## Early measurements

A separate single-kernel experiment used `tests/throughput.rs`, 11 samples and 1,000,000 iterations each. These observations informed opcode specialization.

| Observation | Native ns/iteration | Generated ns/iteration | Ratio | Executable bytes |
|---|---:|---:|---:|---:|
| Before specialization | 1.549 | 2.651 | 1.71 | 374,816 |
| After specialization | 1.800 | 1.857 | 1.03 | 374,240 |

The native reference also changed between runs. These two measurements cannot establish the causal effect of one optimization or predict throughput on larger programs.

A second smoke test used the three-kernel matrix on Linux x86-64 with Ohm 1.100.0-18, mold, a prebuilt debug compiler, and release guest executables. Each profile ran 11 samples of 10,000 iterations. Each cell below shows generated and native median nanoseconds per iteration, respectively.

| Profile | Mix | Ring | Calls | Build seconds | Build peak KiB | Binary bytes |
|---|---:|---:|---:|---:|---:|---:|
| balanced | 1.617 / 1.386 | 3.744 / 2.441 | 25.305 / 0.571 | 5.48 | 210,432 | 356,720 |
| fast-build | 2.717 / 1.424 | 7.096 / 2.575 | 71.369 / 0.719 | 5.89 | 206,904 | 359,568 |
| speed | 1.562 / 1.422 | 3.265 / 2.470 | 15.669 / 0.572 | 11.56 | 215,388 | 346,088 |
| size | 5.253 / 2.503 | 6.541 / 3.200 | 42.114 / 2.496 | 7.96 | 204,900 | 304,360 |

The combined WAT was 1,191 bytes and produced 63,319 bytes of Rust in each profile. These are development snapshots on a shared machine with other builds running. Eleven samples leave the high percentiles dominated by individual scheduling interruptions. Use a quiet runner and more samples before setting regression gates. Generation measurements from a debug translator should never be compared with release throughput targets.

The function-call loop exposed the largest remaining gap. Native Rust can inline and simplify the helper. Explicit Wasm call frames perform additional dispatch and accounting. Prioritize measurements of leaf-call specialization with tests for fuel, depth limits, return values and traps. The ring workload should guard future bounds-check changes. Passing the mix benchmark alone says little about these two cases.

## Leaf substitution

A second pass replaces direct calls to short integer-only leaves with bounded inline frames in balanced and speed builds. Recursion stays on the explicit guest stack. The caller checks the same stack quota and call depth and propagates traps through the same typed results. A balanced run of 21 samples of 50,000 iterations measured 4.597 ns per call-loop iteration against 0.584 ns native. Mix measured 1.741 vs 1.482 and ring 3.542 vs 2.851. Samples and host contention differed from the earlier run, so these are observations, not a controlled speedup claim.

An independent balanced run used 101 samples of 50,000 iterations following leaf substitution. The generated Rust totaled 63,828 bytes. Process contention affected both implementations, especially the high percentiles.

| Kernel | Native p50 / p95 / p99 (ns) | Generated p50 / p95 / p99 (ns) | Median ratio |
|---|---:|---:|---:|
| Mix | 1.445 / 5.926 / 10.926 | 1.669 / 3.093 / 5.302 | 1.16 |
| Ring | 2.533 / 19.065 / 45.971 | 3.223 / 15.651 / 50.879 | 1.27 |
| Calls | 0.587 / 5.430 / 35.656 | 4.225 / 17.072 / 41.111 | 7.19 |

The remaining call-loop cost warrants separate profiling of quota checks, fuel charges and register copies before further changes.

## Function profiles

Collect a representative workload and supply the resulting counts to a second compilation of the same module.

```sh
igata run tests/fixtures/mix.wat mix 42 10000 --profile-funcs mix.counts
igata compile tests/fixtures/mix.wat --hot-funcs mix.counts --profile speed -o mix-optimized
igata bench tests/fixtures/mix.wat mix 42 1000 --iterations 100 --profile-funcs repeated.counts
```

Each line contains an original Wasm function index and a nonzero entry count, separated by a space. Higher counts appear first, with ties broken by ascending index. Benchmark counts accumulate over repeated invocations. The runner creates a new file only after successful invocation, refusing to overwrite an existing destination. Use a fresh filename for each collection. Keep each profile with the exact Wasm input used to produce it. Function indices can change across builds.

For direct embedding, `igata compile INPUT --profile-funcs` enables counters on the generated runtime. Read `instance.rt.function_counts` after running your workload. Collection adds instrumentation and disables leaf substitution to keep calls visible. Measure performance separately with instrumentation disabled.

The CLI marks functions with at least one percent of the highest entry count as hot. A hot profile can expand the integer-leaf substitution budget and mark infrequently called bodies cold. Counts describe call frequency only. A single entry can contain the majority of a program’s runtime. Verify changes on independent inputs.

A 101-sample balanced regression check after introducing optional counters, with collection disabled, measured medians of 1.779 ns for mix, 3.593 ns for ring and 4.635 ns for calls. The generated crate contained 70,929 Rust source bytes and passed every numerical and memory comparison. This single run includes other compiler changes and cannot isolate instrumentation overhead.

## Native C, V8 and Wasmtime

Optional comparison mode requires a POSIX C11 compiler, Node and the Python `wasmtime` package. Install benchmark tools in an isolated environment before starting offline measurements. Generated crates and the default performance matrix do not depend on these tools.

```sh
python3 -m venv target/perf-env
. target/perf-env/bin/activate
python3 -m pip install wasmtime==51.0.0
RUSTUP_TOOLCHAIN=ohm IGATA_COMPARE=1 bash scripts/perf.sh balanced
```

The script assembles the combined WAT once and supplies the same Wasm binary to Igata, Node's V8 and Wasmtime. The report includes that binary's SHA-256 digest. The C11 reference uses unsigned 32-bit arithmetic and `-O3`. Every implementation executes the same seed sequence, loop counts, warm-ups and retained ring state. Any result mismatch fails the command, including a mismatch during warm-up.

One Linux x86-64 run with 101 measured samples of 50,000 iterations each produced these medians in nanoseconds per iteration. The compilers were Ohm 1.100.0-18 and GCC 14.2.0. The engines were V8 13.6.233.17-node.66 and Wasmtime 51.0.0. The input binary was 259 bytes.

| Kernel | Igata balanced | Native Rust | Native C | V8 | Wasmtime via Python |
|---|---:|---:|---:|---:|---:|
| Mix | 1.580 | 1.477 | 1.441 | 1.427 | 2.014 |
| Ring | 3.239 | 2.571 | 2.379 | 2.431 | 3.692 |
| Calls | 4.040 | 0.594 | 0.577 | 0.589 | 3.015 |

These are end-to-end loop timings with one host-to-guest call per sample. The Wasmtime column includes Python binding overhead, amortized over the loop. Guest instantiation and engine compilation are excluded. Engine defaults differ from Igata's budget checks. Native and JIT compilers may inline or simplify the calls loop. All measurements came from the same shared host in successive runs. Differences in scheduler load, runtime overhead and optimization policy prevent drawing universal engine rankings from this sample.

## LLVM profile-guided optimization

LLVM PGO instruments native control flow. It can be combined with Igata's Wasm function counts, which guide source generation earlier. No additional runtime dependencies are required.

```sh
# With an upstream Rust toolchain
rustup component add llvm-tools-preview
IGATA_PGO=1 bash scripts/perf.sh balanced

# With a preinstalled Ohm toolchain and a matching llvm-profdata on PATH
RUSTUP_TOOLCHAIN=ohm IGATA_PGO=1 bash scripts/perf.sh balanced
```

The script looks for `llvm-profdata` in the active compiler's target tools directory, then on PATH. Override discovery with `LLVM_PROFDATA` when the matching binary is installed separately. Check the LLVM version reported by `rustc -vV` and `llvm-profdata --version`. A mismatched tool can reject the raw data.

For a generated crate with a representative executable, use the standalone helper from the repository root. The output directory must be new. Replace the arguments following the output directory with your workload's training arguments.

```sh
python3 scripts/pgo.py guest/Cargo.toml target/guided --train training-input
```

The helper builds the single executable with instrumentation, runs it once with the supplied arguments, merges its profiles, then rebuilds with profile use. It reports timing, merged profile size and the optimized executable's path relative to the output directory. Both builds use offline Cargo, the same explicit host target, release profile, and Linux GNU mold linker flags. The training run executes trusted native code and inherits the current environment. Use synthetic data and keep raw profiles and build products private. The [rustc PGO guide](https://doc.rust-lang.org/rustc/profile-guided-optimization.html) explains the compiler flags.

The matrix uses different seeds for training and measurement. It verifies each result against the native Rust reference and compares the optimized series with the baseline. Training and measurement share the same kernels, so this tests generalization to new values within those workloads only. PGO is opt-in. Inspect build cost and regressions on other workloads before adopting it.

A combined `IGATA_COMPARE=1 IGATA_PGO=1` balanced run with Ohm and LLVM 23.1.5 used 101 samples of 50,000 iterations. The 80,848-byte merged profile produced a 364,848-byte executable, compared with 365,680 bytes for the plain release build.

| Kernel | Plain median ns | PGO median ns |
|---|---:|---:|
| Mix | 1.640 | 1.636 |
| Ring | 3.384 | 2.640 |
| Calls | 3.549 | 2.878 |

The instrumented build took 5.27 seconds, training 0.33 seconds, merging 0.12 seconds and rebuilding 5.33 seconds. The plain build took 8.64 seconds. The p95 values varied substantially under concurrent load, so treat these numbers as one observation. In particular, the mix medians are effectively indistinguishable at this precision.

## Worker cancellation checks

The standard runtime checks the owner cancellation token at budget checkpoints. When a worker is active, a second optional token can cancel the current request without signalling unrelated snapshots. The ordinary synchronous execution path pays an option check and performs no additional atomic load when no worker token is installed.

A 101-sample balanced run of direct calls after adding worker support measured 1.434 ns per mix iteration, 2.532 ns per ring iteration and 5.597 ns per calls iteration. This run includes concurrent development changes and does not isolate the cost of cancellation. It excludes thread startup, queueing and waking an executor.

## WASI checkpoint cost

Run `cargo test --release --test wasi snapshot_large_host_timing -- --ignored --nocapture` to measure a host clone and a one-byte positional write on the new branch. Each trial starts with 4 MiB of stdin, a 4 MiB read-only file and an open 4 MiB zero-filled scratch file. The original host stays live. This isolates host state, excluding guest memory, guest execution, setup and branch destruction.

| Buffer strategy | Host clone | First scratch write |
| --- | ---: | ---: |
| Eager copies | 6.66–10.03 ms | 4.52–4.74 µs |
| Copy on write | 0.25–0.45 µs | 115–259 µs |

These ranges cover four local optimized runs per strategy, each reporting the median of 101 trials on a shared machine. Allocator reuse, zero pages, cache state and scheduling affect the numbers. The first write now copies the affected 4 MiB file. A branch that only reads input skips all three payload copies. Metadata costs still scale with descriptor and file counts. Benchmark the complete guest separately, especially when large linear memories dominate checkpoint time.

## Generated SIMD dispatch

```sh
cargo +ohm test --locked --offline --test native_simd -- --ignored --nocapture
```

The [manual SIMD benchmark](../tests/native_simd.rs) compiles the same
generated guest twice in release mode. Both builds disable default features.
Only the second guest build enables `native-simd`. Each iteration performs
`i32x4.add`, `v128.xor` and `i32x4.sub` on two dependent vectors. After a
warm-up, the harness times 11 calls with different seeds and 500,000
iterations each. The timer covers the guest call, including two final
vector stores. Outside the timer, the driver compares all eight resulting
lanes with independent Rust arithmetic. All builds produced checksum
`0x8c488a3cbb27fd8d`.

These are median nanoseconds per loop iteration from successive local
experiments on Linux x86-64 with SSE2, Ohm 1.100.0-18 and mold.

| Lowering and arithmetic | Portable | With `native-simd` |
| --- | ---: | ---: |
| General SIMD evaluator | 161.430 | 89.090 |
| Constant opcode for integer operations and direct XOR | 136.212 | 6.008 |
| Same lowering with packed portable wrapping arithmetic | 10.920 | 12.535 |

The first specialization exposed the two arithmetic opcodes to LLVM and
removed the evaluator call for XOR. Packed wrapping arithmetic then made
the portable path independent of the generic per-lane loop for add and
subtract. This test exercises only 32-bit lanes and a register-heavy loop.
Results depend on compiler optimizations, host features and machine load.
Two repeats of the middle stage measured 126.870 and 123.300 ns for
portable code and 11.223 and 6.628 ns with the feature enabled. The final
stage repeated at 5.987 and 7.127 ns for portable code and 8.692 and
5.725 ns with the feature enabled. Both paths improved over the general
evaluator. The faster of the two final paths varied between runs on this
shared host. The test has no timing pass threshold. On unsupported targets
the feature uses the portable implementation.
