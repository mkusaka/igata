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
