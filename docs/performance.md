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
