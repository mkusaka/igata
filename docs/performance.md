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

Every warm-up and timed result must equal the native reference.
The harness calculates nearest-rank p50, p95 and p99 independently.
The median ratio divides generated time by native time. Native Rust
shares the guest's release profile, so compare absolute times as well.

The report includes `fuel_per_sample` for each kernel. Every warm-up
and timed sample must consume four units plus 13 per iteration for
`mix`, 23 for `ring` or 15 for `calls`. The harness checks these counts
across the selected profiles and reads fuel outside the timed region. The generated time includes export entry, dispatch, safety checks
and fuel accounting, so this ratio cannot isolate fuel overhead.

The harness compares generated file paths, contents and modification times
before and after regeneration. It fails if any differ, before measuring
the unchanged Cargo build. The comparison is outside the recorded command
times.

Set `IGATA_BINARY_INPUT=1` with WABT's `wat2wasm` on PATH to translate
a binary instead of WAT. Binary runs record the exact input length and
SHA-256. Generation and regeneration report decimal MB/s and the ratio
of process peak RSS bytes to Wasm bytes. `rust_bytes_per_wasm_byte` uses
the emitted Rust source before adding the benchmark driver. Encoding
the WAT is outside the measured command. On this small fixture, process
startup and the fixed runtime dominate these ratios.

### Scalar dispatch metadata

Using two one-codegen-unit Rust 1.101.0 builds of each variant on Linux
x86-64, an isolated GoogleSQL function table probe measured the impact of
emitting scalar entries through a const constructor.

| Table source | Rust bytes | Peak RSS (KiB) | Elapsed (s) |
|---|---:|---:|---:|
| Field literals | 5,176,390 | 1,575,904–1,581,584 | 7.74–11.08 |
| Scalar constructors | 1,250,330 | 427,620–429,540 | 3.54–4.29 |

The probe used the function table from a pinned GoogleSQL guest generated
at `95962cc7` and replaced defined function pointers with the same stub
in both variants. It retained the table indices and import metadata.
These measurements cover the table in isolation. Whole-guest build
memory, linkage and SQL execution require separate measurements.

On a generation-only run with the same pinned GoogleSQL input and entry
selection, the actual root source shrank from 6,369,114 to 2,727,039
bytes. Re-expanding the scalar constructor calls and removing their
definition produced the original root source byte for byte.

### Pinned workload generation

Run `IGATA_WORKLOAD_GENERATION=1 bash scripts/workloads.sh large` to
measure fresh Rust generation for the five pinned Wasm workloads. This
mode builds a release translator by default. If you set `IGATA_BIN`,
use a release build for comparisons and record its revision. With
`IGATA_WORKLOAD_DIR`, the script checks the local inputs against the same
pinned SHA-256 digests.

Each JSON line identifies the workload, Wasm digest and size, host OS and
architecture, and compiler arguments. It records generated Rust bytes
across all emitted crates and uses the binary-input field names and units
described above. Timing starts before launching the translator and
ends after it exits. Input acquisition, hash checks and output sizing
happen outside the timer. The mode skips generated Cargo builds and
correctness tests. On Linux, this mode uses `cc` to build a small
[`wait4` launcher](../scripts/workloads/generation-time.c) once outside
the timed runs. This avoids counting Python's resident memory toward
the translator's peak. Other platforms retain the Python launcher, whose
resident set at launch can raise the reported peak for small guests.
Compare measurements made with the same launcher.

Use `IGATA_WORKLOAD_GENERATION=paired bash scripts/workloads.sh large`
for a filtered run followed by a full-module run on each verified input.
Set `IGATA_WORKLOAD_GENERATION_ORDER=full-first` for the opposite order;
`filtered-first` is the default. Alternate the two orders across repeat
trials, keeping the raw JSON lines in separate files so the order remains
observable. The full-module invocation removes the entry selection,
preserves other compiler flags and writes to a separate fresh directory.
The order option is valid only with paired generation. The ten JSON lines have
a `scope` of `entry-filtered` or `full-module`. The original `=1` command
still emits five filtered rows without this extra field.

Select **Benchmark filtered and full-module Rust generation on pinned Wasm**
in the manual CI workflow to collect both reports. The
`large-workload-generation` artifact contains the original five-row
`large-workload-generation.jsonl` and a separate
`large-workload-generation-full.jsonl`. Before upload, the workflow
checks the workload list, input sizes, digests and compiler arguments
for each pair. All ten measurements must report the same operating system
and architecture. The checker compares the byte ratios against the raw
sizes and checks throughput against elapsed time, allowing for rounding
in both fields. Run `node scripts/workloads/test-generation.cjs` to check
the report validator without downloading guests. The filenames identify
the scope in these reports.

A single filtered-first pair can reflect cache warmth and scheduler load.
Use repeated trials with alternating order for performance decisions.

### Instance startup

`first_launch` measures the first process launch through initialization,
destruction and exit. It does not flush filesystem caches.
`first_launch.init_ns` measures instance construction inside this first
process. The top-level `init_ns` records the same operation inside the
subsequent benchmark process.

### Instance initialization distributions

Run `IGATA_INIT_SAMPLES=101 bash scripts/perf.sh balanced` to measure
instance initialization separately from the kernel timings. Use 1 to 1,001
samples per series. The report retains `first_launch` and includes nearest-rank
p50, p95 and p99 in nanoseconds under `initialization`.

- `fresh_process_instance_ns` measures the first instance in each new process,
  including the instance sample from `first_launch`. The timer is inside the
  process, so process launch, executable loading before the timer, and
  teardown are outside this distribution. Filesystem caches may be warm.
- `warm_process_instance_ns` measures repeated fresh instances in one process
  after three initial instances. Each instance is dropped outside the timer.

Both series start the timer before constructing `Limits` and stop it when
`Instance::new` returns, including any guest initialization it runs.
This mode skips the kernel timing runs and does not combine with the engine,
wasm2c or PGO modes. Use a quiet host and enough samples when interpreting
the high percentiles.

## Local release measurements on 2026-12-30 UTC

These single runs used release Igata from `5b395fac` and the measurement
harness from `0240377c`. The shared Linux x86-64 host used Rust and Cargo
1.101.0 and exposed nine CPUs to the benchmark process.
Linux load averages (1, 5 and 15 minutes) before the snapshot test and
engine comparison were 8.04 / 4.90 / 2.06 and 7.55 / 4.85 / 2.06,
respectively. Load was unrecorded for the earlier workload generation
and initialization runs. Scheduling, allocator reuse and cache state can
affect these measurements, especially the tails.

### Generation from pinned Wasm inputs

Each run used the `large` suite's existing `--entry` filters. The input
byte count covers the complete pinned Wasm file and the emitted Rust byte
count covers the selected entry points and retained code. Throughput uses
the complete input size divided by generation time. These measurements apply to
the entry-filtered compilations.

| Workload | Wasm bytes | Rust bytes | Generation ms | Wasm MB/s | Peak RSS KiB |
|---|---:|---:|---:|---:|---:|
| MicroPython | 1,117,330 | 223,616 | 41.627 | 26.84 | 12,160 |
| QuickJS | 1,151,919 | 221,449 | 32.968 | 34.94 | 12,288 |
| Graphviz | 1,507,296 | 338,011 | 49.982 | 30.16 | 12,544 |
| SQLite | 909,466 | 258,096 | 58.409 | 15.57 | 12,032 |
| Lua | 520,025 | 222,616 | 20.595 | 25.25 | 11,648 |

### Full-module generation

The same release translator compiled each verified Wasm input with
`igata compile INPUT.wasm -o OUTPUT` into a fresh output directory.
This used the default profile and entry selection for the whole module.
The translator still applies its normal reachability and emission passes.
A minimal C launcher measured elapsed time and obtained peak RSS using
`wait4`. This reduces the launcher footprint carried into the child.
The timer covers one translator invocation per workload, with hashing
and output sizing outside the timer. The generated crates were left
unbuilt. The shared host exposed nine CPUs. The 1-, 5- and 15-minute
load averages before each measured command ranged from 7.31 to 8.00,
6.33 to 6.49, and 3.10 to 3.17, respectively.

Peak RSS and generated Rust ratios divide bytes by the size of the
pinned Wasm file. The goal rows show the §7.1 throughput floor and both
size ceilings.

| Workload | Generation ms | Wasm MB/s | Peak RSS KiB | Peak RSS / Wasm | Rust bytes | Rust / Wasm |
|---|---:|---:|---:|---:|---:|---:|
| MicroPython | 231.917 | 4.82 | 17,312 | 15.87× | 12,571,487 | 11.25× |
| QuickJS | 280.687 | 4.10 | 20,312 | 18.06× | 12,543,825 | 10.89× |
| Graphviz | 315.045 | 4.78 | 19,212 | 13.05× | 14,612,552 | 9.70× |
| SQLite | 260.972 | 3.48 | 16,204 | 18.25× | 10,624,730 | 11.68× |
| Lua | 125.999 | 4.13 | 14,608 | 28.77× | 4,990,720 | 9.60× |
| Initial goal |  | ≥10 |  | ≤20× |  | ≤30× |
| Long-term goal |  | ≥100 |  | ≤5× |  | ≤10× |

In this run, throughput reached 35–48% of the initial goal. Four workloads
met the initial peak RSS ceiling and all five met the initial Rust source
ceiling. Graphviz and Lua also met the long-term Rust source ceiling.
None met either the long-term throughput floor or the long-term peak RSS
ceiling. These observations reflect shared-host load and the default
compiler settings.

The original Python-launched measurements reported 16,260 KiB for both
MicroPython and Lua. The C launcher reported 17,312 KiB for MicroPython
and 14,608 KiB for Lua. A paired rerun through Python reported 17,636 KiB
and 15,632 KiB, respectively. These differences do not establish a single
cause for the original matching values. For each workload, the two
rerun launchers produced identical paths and SHA-256 file digests, and
the generated Rust byte totals matched the original run.

### Balanced instance initialization

The 1,191-byte WAT fixture produced 178,357 bytes of Rust. Each series
retained 101 samples. The warm-process series discarded three warm-ups.
The first process took 1.975 ms through exit, with 25,016 ns inside the
initialization timer.

| Instance series | p50 / p95 / p99 (ns) |
|---|---:|
| Fresh process | 27,067 / 39,512 / 56,597 |
| Warm process | 1,651 / 1,768 / 1,933 |

### Private linear memory checkpoint cost

`cargo test --release --test snapshot_cost -- --ignored --nocapture`
timed 101 trials per operation and memory size after three warm-ups. The
test rotates operation order and uses a unit host. The first write times
mutable access to the cloned checkpoint and a one-byte store. Setup,
validation and destruction are outside the timers.

| Private memory | Operation | p50 / p95 / p99 (ns) |
|---|---|---:|
| 64 KiB | Deep fork | 1,813 / 1,974 / 3,390 |
| 64 KiB | Checkpoint clone | 29 / 38 / 41 |
| 64 KiB | First write with detach | 1,820 / 1,858 / 1,889 |
| 4 MiB | Deep fork | 335,730 / 396,842 / 472,863 |
| 4 MiB | Checkpoint clone | 67 / 136 / 155 |
| 4 MiB | First write with detach | 336,150 / 428,877 / 495,567 |

### Balanced engine comparison

The comparison used the 259-byte assembled Wasm, GCC 14.2.0, V8
13.6.233.17-node.66 and Wasmtime 51.0.0 via Python. Each kernel used 101
measured samples of 50,000 iterations. All correctness checks passed.
Each cell lists p50 / p95 / p99 in nanoseconds per iteration.

| Kernel | Igata balanced | Native Rust | Native C | V8 | Wasmtime |
|---|---:|---:|---:|---:|---:|
| Mix | 1.6754 / 2.2789 / 3.3224 | 1.6707 / 2.2615 / 2.7877 | 1.6706 / 2.7791 / 19.7949 | 1.6950 / 3.7951 / 6.0365 | 2.2231 / 3.0624 / 4.8371 |
| Ring | 3.0325 / 4.2197 / 4.6858 | 2.6914 / 3.8355 / 4.1526 | 3.0333 / 5.4565 / 11.5453 | 3.2755 / 5.9026 / 8.7393 | 3.6205 / 5.2139 / 5.6753 |
| Calls | 0.6734 / 1.0056 / 1.5027 | 0.6687 / 1.0361 / 1.6320 | 0.6685 / 1.1634 / 1.8746 | 0.6923 / 2.6280 / 5.1630 | 2.1978 / 5.3651 / 7.0085 |

Generation and regeneration took 2.383 ms and 2.392 ms. The fresh Cargo
guest build took 12.034 s and peaked at 303,396 KiB. The unchanged build
took 19.621 ms. The C reference built in 98.503 ms, peaking at 25,144 KiB.
The resulting Rust guest executable and C reference were 697,112 and
16,280 bytes, respectively. The build measurements include separate
harnesses and toolchains. The loop timings reflect successive runs under
different engine optimization and metering policies, plus one binding
call per Wasmtime sample.

## Local repeated paired generation baseline on 2026-12-31 UTC

At main revision `b35701a0`, the standard release compiler (thin LTO, one
codegen unit) built with Rust 1.101.0 and mold 3.1.0 on Linux x86-64.
The run used default generator workers (nine available logical workers),
temporary outputs on the workspace filesystem, and the five pinned Wasm
inputs. Five sequential rounds alternated filtered-first and full-first
(three filtered-first, two full-first). All 50 rows passed the paired
report checker, and each workload's input digest, argument list, platform
and generated Rust byte count agreed between repetitions. Byte counts
alone do not establish file-content equality. These measurements are
for generation only; neither generated guest execution nor Cargo build
performance was measured here. See the [raw reports, input digests and
compiler/lock hashes](performance-data/b35701a0/README.md).

Full-module observations, as median [minimum, maximum]:

| Input | Wasm MB/s | Peak RSS / Wasm | Rust bytes / Wasm |
|---|---:|---:|---:|
| MicroPython | 12.99 [8.69, 14.52] | 13.58 [13.01, 13.98] | 11.15 |
| QuickJS | 13.31 [10.79, 16.25] | 15.14 [14.97, 15.74] | 10.81 |
| Graphviz | 15.84 [14.11, 18.04] | 10.21 [9.89, 10.31] | 9.51 |
| SQLite | 12.48 [11.10, 14.66] | 14.84 [14.68, 15.30] | 11.46 |
| Lua | 13.61 [13.48, 14.49] | 22.86 [22.48, 23.16] | 9.49 |

All five full-module medians exceed the initial 10 MB/s objective, but
one MicroPython observation was 8.69 MB/s. All five source-size medians
are below the initial 30× objective. Four inputs meet the initial 20×
peak-RSS objective; Lua remains over it in every trial (median 22.86×).
No input meets the long-term 100 MB/s or 5× peak-RSS objectives. Graphviz
and Lua alone meet the long-term 10× source-size objective. The earlier
`e9989aed` five-workload observations were single measurements in a
different environment; the numerical differences with this baseline do
not isolate a code-caused speedup. Timing varies with scheduler load and
measurement order, so preserve the distributions for later comparisons.

Entry-filtered observations (separate from full-module target evaluation):

| Input | Wasm MB/s, median [min, max] | Peak RSS / Wasm, median | Rust bytes / Wasm |
|---|---:|---:|---:|
| MicroPython | 51.16 [12.03, 67.37] | 6.23 | 0.20 |
| QuickJS | 67.24 [47.72, 72.59] | 6.16 | 0.19 |
| Graphviz | 54.17 [46.45, 58.40] | 5.75 | 0.21 |
| SQLite | 44.22 [34.65, 46.86] | 7.79 | 0.28 |
| Lua | 46.10 [40.15, 52.44] | 11.34 | 0.43 |

The filtered measurements are not substitutes for full-module throughput
or memory objectives. Runtime, startup, fuel overhead and final guest
correctness require independent measurements.

### Lua peak-RSS worker-count diagnostic

The same release compiler and pinned 520,025-byte Lua module were used
for five paired trials each at one, two, three, four and five explicit
workers versus the default. Pair order alternated. The compiler's
[wait4 launcher](../scripts/workloads/generation-time.c) measured formal
translator peak RSS, with complete output trees hashed outside the timer.
All 50 output trees had SHA-256
`77823f0e9552cffd412ae8b3e72dc53bf89e339832830e4efd2774644f0fec1b`
under this harness's path-and-content encoding and 4,937,470 generated
Rust bytes. See the [raw paired and diagnostic reports](performance-data/b35701a0/README.md#lua-worker-count-diagnostic).

| Explicit workers | MB/s median [min, max] | Peak RSS / Wasm median [min, max] | Paired time ratio | Paired peak ratio |
|---:|---:|---:|---:|---:|
| 1 | 6.17 [3.17, 7.18] | 16.61 [16.35, 16.93] | 1.913 | 0.734 |
| 2 | 9.10 [8.61, 9.56] | 17.19 [16.95, 17.30] | 1.549 | 0.754 |
| 3 | 10.80 [9.36, 11.85] | 18.30 [17.88, 18.90] | 1.357 | 0.805 |
| 4 | 12.06 [10.33, 13.10] | 19.23 [18.24, 20.01] | 1.010 | 0.852 |
| 5 | 13.23 [11.45, 14.33] | 19.53 [19.23, 20.69] | 1.128 | 0.872 |

Four workers offer the best observed balance here: both initial medians
are satisfied, all five throughput samples exceed 10 MB/s, and the paired
median peak is 85.2% of the default. One four-worker RSS observation was
20.01×, just above the objective; therefore this is not proof that every
trial satisfies the ceiling. Three workers reduce RSS further but one
throughput observation falls below 10 MB/s. Five workers have a larger
RSS tail. Different paired baseline runs also vary in time.

The separate Linux process sampler observed the first sampled maximum
`VmHWM` with more than one thread in all nine runs using default, two or
four workers. The compiler's only parallel lowering `thread::scope` is
in `partition::lower_batch`; this associates the sampled high-water mark
with parallel lowering, not a Cargo build or guest execution. Sampling may
miss short-lived peaks (one default diagnostic run substantially
under-observed the formal RSS), so it is not allocation-level attribution
and is not used for throughput or peak-target scoring.

A candidate policy for later testing is to cap automatically chosen
workers by the number of 128 KiB units of total encoded function-body
bytes, rounded up, with at least one worker. This is half the current
per-worker encoded batch budget. On the pinned inputs this predicts
8 workers for MicroPython (1,043,353 body bytes), 8 for QuickJS
(1,025,521), 9 for Graphviz (1,064,272), 7 for SQLite (794,463) and 4 for
Lua (496,713) on the nine-worker host. Explicit worker arguments would be
unchanged. This policy is a proposal, not an implemented or verified
improvement; compare its actual behavior on all five workloads before
changing the default.

The proposed counts were subsequently simulated using explicit worker
arguments on the same release compiler: five alternating default vs
candidate pairs per input. All 50 complete generated trees matched
within their workload. The [raw reports](performance-data/b35701a0/README.md#explicit-simulation-of-the-proposed-automatic-worker-cap)
record each paired observation.

| Input | Candidate workers | Candidate MB/s median [min, max] | Candidate RSS / Wasm median [min, max] | Paired time ratio | Paired peak ratio |
|---|---:|---:|---:|---:|---:|
| MicroPython | 8 | 14.90 [11.14, 16.29] | 12.63 [12.493, 12.933] | 0.917 | 0.942 |
| QuickJS | 8 | 14.20 [12.82, 15.62] | 13.51 [13.103, 14.874] | 1.003 | 0.904 |
| Graphviz | 9 | 16.04 [8.58, 17.15] | 10.07 [9.875, 10.402] | 0.904 | 0.995 |
| SQLite | 7 | 12.83 [11.65, 14.15] | 13.90 [13.376, 14.155] | 0.935 | 0.946 |
| Lua | 4 | 10.64 [6.29, 12.12] | 19.17 [18.998, 20.014] | 1.285 | 0.820 |

All five candidate medians meet the initial generation throughput and
RSS objectives in this simulation, with unchanged Rust source sizes. Lua
has a paired median peak 18.0% lower than the default but a paired median
time 28.5% longer in this round set. Its maximum observed RSS ratio was
20.014 and minimum throughput 6.293 MB/s; it does not meet both objectives
on every trial. Graphviz's explicit count equals the default nine yet
its timings vary appreciably, including an 8.576 MB/s sample. The full
comparison must retain those tails and measure the actual adaptive
policy before adoption. This simulation is not a measured compiler patch
and does not establish a general speedup or the long-term targets.

### Actual experimental automatic worker cap

An isolated compiler candidate (`e73cb8dd87b5f1154188300eb1b4e7c97c90874eca8e9321fecf5a121b54626a`)
caps the automatically selected lowering worker count at
`min(clamp(available, 1, 64), max(1, ceil(body_bytes / 131072)))`.
The total body-byte count uses saturating addition. Explicit worker
arguments keep their previous clamp to 1–64. The candidate was based on
the same compiler sources, Cargo manifest and lock as the baseline
release; only the worker-selection code and an error-order test differ.
This is an experiment and is not evidence that the candidate has been
adopted in the main compiler.

Both compiler binaries were built with the locked offline release
profile, Rust/Cargo 1.101, mold 3.1, thin LTO, one codegen unit and
one Cargo build job. Candidate build time was 2m 03s and its SHA-256 is
`5793532e2dd27aab519a1e0684806f0fa35a6ff92d324d2b97fe5f323b6e7d88`.
The baseline is the earlier `b35701a0` binary
`29c4a15e3e859e97bb3759c79521a2731047438281e2670a9c423bbd89d7dcc1`.
A nine-CPU Linux x86-64 host (kernel 6.18.64) ran five rounds with both
compilers using the same five pinned Wasm inputs and exact generation
arguments. Compiler order and scope order alternated across rounds.
No other local compiler build or proof solver ran during the timing
window. Each of ten ten-row batches passed the existing strict
generation report validator, for 100 observations. Output
sizing and separate tree comparisons were outside the timer. The
[raw paired and output receipts](performance-data/b35701a0/README.md#actual-experimental-automatic-worker-cap)
include the harness, metadata and summary distributions. The previous
baseline's single-compiler rounds are not substituted for the fresh
paired baseline measurements below.

Full-module generation:

| Input | Baseline median MB/s | Candidate MB/s median [min, max] | Baseline median RSS/Wasm | Candidate RSS/Wasm median [min, max] | Paired time ratio | Paired peak ratio |
|---|---:|---:|---:|---:|---:|---:|
| MicroPython | 16.90 | 17.75 [16.75, 18.69] | 13.073 | 12.695 [12.629, 13.065] | 0.929 | 0.977 |
| QuickJS | 16.79 | 15.96 [11.23, 19.12] | 15.201 | 13.441 [13.210, 13.658] | 0.897 | 0.878 |
| Graphviz | 14.88 | 16.43 [13.75, 19.28] | 10.014 | 10.006 [9.894, 10.166] | 0.772 | 1.005 |
| SQLite | 11.84 | 12.28 [10.52, 12.89] | 14.606 | 13.687 [13.606, 14.124] | 0.918 | 0.940 |
| Lua | 13.16 | 11.42 [9.92, 13.05] | 23.031 | 18.951 [18.809, 19.494] | 1.136 | 0.825 |

Entry-filtered generation:

| Input | Baseline median MB/s | Candidate MB/s median [min, max] | Baseline median RSS/Wasm | Candidate RSS/Wasm median [min, max] | Paired time ratio | Paired peak ratio |
|---|---:|---:|---:|---:|---:|---:|
| MicroPython | 50.95 | 63.62 [17.61, 66.70] | 6.155 | 6.291 [6.082, 6.423] | 0.942 | 1.010 |
| QuickJS | 62.39 | 58.39 [28.37, 63.39] | 6.130 | 6.148 [5.906, 6.368] | 1.144 | 1.007 |
| Graphviz | 63.95 | 58.08 [42.86, 68.79] | 5.704 | 5.650 [5.628, 5.853] | 1.021 | 1.005 |
| SQLite | 49.38 | 47.27 [33.38, 53.23] | 7.755 | 7.652 [7.481, 7.873] | 1.012 | 1.005 |
| Lua | 50.88 | 47.59 [46.39, 50.93] | 11.311 | 11.350 [11.098, 11.579] | 1.069 | 1.003 |

All five candidate full-module medians meet the initial 10 MB/s,
20× RSS and 30× Rust source-size objectives, with unchanged source
sizes. All 25 candidate full-module RSS observations meet 20×; Lua
has median 18.951 and maximum 19.494. However its minimum speed is
9.924 MB/s, so the initial objectives are not met on every trial.
Lua pays a 1.136 paired median time ratio for a 0.825 paired peak RSS
ratio. QuickJS filtered generation has a 1.144 paired median time
ratio; the other filtered ratios range from 0.942 to 1.069. These
are real tradeoffs in the tested runs, with substantial timing
variation across pairs. The long-term 100 MB/s and 5× RSS goals
remain unmet by all five full workloads; unchanged full source-size
ratios meet 10× only on Graphviz and Lua.

Outside timing, the complete generated trees (sorted relative paths
and file contents, including non-Rust files) agreed across both
compilers for all ten default scope/workload combinations and six
additional explicit-worker combinations (Lua, both scopes, workers
1, 4 and 9). All sixteen comparisons passed. This is deterministic
output evidence for the selected inputs, not a proof for every input
or the completion of guest runtime or compiler semantic verification.

On the same experimental source revision, ordinary locked offline
Cargo tests ran separately from performance measurements. Both
partition unit tests passed, including the new worker boundary and
monotonicity check; all five output tests passed, including automatic
versus explicit workers (0, 1, 4 and 64) producing the same first
validation error and preserving preexisting output; all 22 runtime
tests passed, including the budget trap boundary. Two targeted CLI
tests regenerated and built the actual small counter guest using
default generation settings, then verified FuelExhausted and
DeadlineExceeded. All 31 selected tests passed. The
[focused test commands and log hashes](performance-data/b35701a0/README.md#experimental-candidate-focused-regression-receipt)
record the exact scope. These tests do not establish general compiler
equivalence or cover all generated crates, all tests, or formal proof.
Adoption is a separate decision.

### Repeated experiment on the fused-memory baseline

The preceding measurements isolate the worker policy on the older
`b35701a0` compiler sources. A new paired experiment uses main
`913ab5a61912c56073a761d6e4cb2ea7c2f677156471469d7da5be9e7d1c243a`
(equivalent local source `2f3c231a439684165d156d6a67539e9ee7d28dc1eb7cadf29bcd46432eb108af`,
tree `c5fab32622377ee6e2b39e9536d7811b3908d44ed1986b69e30e7e2d02ed59e0`).
The isolated combined candidate
`f80ba68d849c7837698f7f95e5857190598b404690baeb8e62532a90fb0c3afc`
(tree `c5f2b33cd8b273fccc0be599237028d0e2eaa2dcca9ed16aa8f72b6c5e9965b3`)
reapplies the exact worker-selection patch; the new fused-memory
runtime and lowering sources, manifest and lock are identical in the
two compared checkouts. The baseline and candidate were built separately
with locked, offline, release Cargo, one build job, Rust/Cargo 1.101,
mold 3.1, thin LTO and one codegen unit. A first attempt using a shared
target completed in 0.02 seconds and returned the identical baseline
binary hash; this did not establish candidate compilation and was
excluded entirely. The independent fresh candidate build actually
compiled Igata and returned a different binary hash. Baseline build
2m 08s, candidate build 2m 06s.

- Baseline binary SHA-256:
  `e45b409443d0c4d150e02f9b17e65707b74c0b07ea9f8c1a331e14df9fb491ba`.
- Candidate binary SHA-256:
  `60a845b9bf849507fdf753039f6819380128def290b24da90da8fa176647844b`.

The same five Wasm hashes, two scopes and arguments were used on the
nine-CPU Linux host, with compiler and scope order alternating over
five paired rounds. No other local build or verifier ran during timing.
All ten strict report validators passed, all 100 measured source-size
comparisons agreed within pairs, and all sixteen full output trees
agreed outside timing (default for all five inputs and both scopes, plus
Lua's explicit workers 1, 4 and 9 for both scopes). Source size is
compared to the new baseline, not forced to equal the earlier source
revision. See the
[complete raw reports and tree receipts](performance-data/b35701a0/README.md#combined-current-source-worker-experiment).

Full-module generation:

| Input | Baseline median MB/s | Candidate MB/s median [min, max] | Baseline median RSS/Wasm | Candidate RSS/Wasm median [min, max] | Paired time ratio | Paired peak ratio |
|---|---:|---:|---:|---:|---:|---:|
| MicroPython | 16.69 | 12.17 [5.43, 16.82] | 13.516 | 12.739 [12.416, 13.201] | 1.371 | 0.940 |
| QuickJS | 17.08 | 11.84 [5.09, 16.72] | 15.055 | 13.380 [13.270, 14.170] | 1.465 | 0.924 |
| Graphviz | 17.85 | 13.67 [9.87, 17.01] | 10.555 | 10.000 [9.767, 10.242] | 1.172 | 0.970 |
| SQLite | 12.98 | 10.46 [6.88, 12.14] | 14.871 | 13.691 [13.408, 14.065] | 1.370 | 0.905 |
| Lua | 12.66 | 10.62 [8.98, 11.20] | 23.165 | 18.841 [18.085, 19.085] | 1.280 | 0.807 |

Entry-filtered generation:

| Input | Baseline median MB/s | Candidate MB/s median [min, max] | Baseline median RSS/Wasm | Candidate RSS/Wasm median [min, max] | Paired time ratio | Paired peak ratio |
|---|---:|---:|---:|---:|---:|---:|
| MicroPython | 57.59 | 45.06 [21.42, 62.96] | 6.437 | 6.199 [6.104, 6.419] | 1.278 | 0.971 |
| QuickJS | 55.06 | 62.31 [47.54, 66.53] | 6.411 | 5.942 [5.821, 6.052] | 0.945 | 0.937 |
| Graphviz | 55.06 | 54.78 [38.65, 57.69] | 5.968 | 5.872 [5.728, 5.910] | 1.005 | 0.967 |
| SQLite | 47.63 | 41.11 [28.72, 45.31] | 8.080 | 7.593 [7.481, 7.791] | 1.177 | 0.934 |
| Lua | 51.84 | 42.66 [22.32, 45.03] | 12.161 | 11.555 [10.830, 12.122] | 1.186 | 0.950 |

The candidate's full-module medians again meet the initial throughput,
RSS and size objectives for all five inputs. All 25 full-module RSS
observations meet the 20× objective; Lua's median is 18.841 and maximum
19.085. But each candidate workload has at least one throughput
observation below 10 MB/s. Full-module Rust/Wasm ratios are unchanged
within this comparison (11.155, 10.811, 9.517, 11.461, 9.498).
The longer-term throughput and RSS objectives remain unmet.

Unlike the older comparison, this round set shows broad timing
regression, including paired median time ratios of 1.371, 1.465, 1.172,
1.370 and 1.280 across the full modules. Filtered MicroPython, SQLite
and Lua also have larger paired median time ratios (1.278, 1.177 and
1.186). Graphviz's automatic worker count is unchanged at nine and
still shows a time-ratio shift; several rounds have considerable
host timing variability, so the two distributions do not isolate
every cause. That uncertainty is not a reason to ignore the measured
regressions or select only the earlier favorable run. The combined
candidate should not be counted as an accepted improvement without
an explicit performance decision and additional controlled evidence.
A possible next check uses adjacent randomized compiler pairs and
baseline-versus-baseline controls. This run remains recorded in full.
Generation results and output equality do not replace ordinary
runtime/Trap/fuel testing or the required formal proof obligations.

The exact combined candidate also completed 31 selected ordinary
release tests, separately from measurements: two partition unit tests,
five output tests, 22 runtime tests, and two exact CLI tests. The CLI
tests regenerated, built and ran the small default-generated counter
guest and verified FuelExhausted and DeadlineExceeded. The release
compiler binary hash was unchanged after the tests. See the
[focused release receipt](performance-data/b35701a0/README.md#combined-candidate-release-tests).
These selected passes do not cover the full suite or prove general
equivalence and do not erase the measured performance regressions.

### Adjacent randomized A/A control and A/B diagnostic

To separate measurement reproducibility from the apparent broad
regression, the same exact fused-memory release baseline and
experimental candidate binaries were used with both identical-binary
A/A controls and A/B comparisons. The schedule was fixed before timing:
eight rounds, five workloads, two scopes, two pair types, two members
per pair; pair blocks shuffled within rounds with seed 20261231 and
each pair type/workload/scope using each arm orientation four times.
Exactly one unmeasured generation per binary/workload/scope warmed the
inputs and program; outputs were always fresh. This is warmed output
generation, not a cold-cache experiment. No cache flush or sample
exclusion was used. The same Linux C wait4 launcher measured each
adjacent invocation, with output sizing outside its timer. No concurrent
local compiler or proof solver ran during timing. All 320 timed
observations in 160 adjacent pairs and all 32 ten-row strict report
validators completed successfully; all 20 warmups exited successfully.
See the
[full schedule, raw rows and summary](performance-data/b35701a0/README.md#adjacent-randomized-aa-and-ab-control).

| Input | Scope | A/A time median [min, max] | A/A outside ±5% | A/B time median [min, max] | A/B peak ratio median |
|---|---|---:|---:|---:|---:|
| MicroPython | full-module | 0.976 [0.810, 1.083] | 5/8 | 1.075 [0.938, 1.368] | 0.965 |
| MicroPython | entry-filtered | 1.089 [0.894, 1.795] | 5/8 | 1.015 [0.909, 1.134] | 1.053 |
| QuickJS | full-module | 0.968 [0.810, 1.118] | 6/8 | 1.008 [0.851, 1.875] | 0.943 |
| QuickJS | entry-filtered | 1.018 [0.900, 3.230] | 4/8 | 0.896 [0.605, 1.293] | 1.063 |
| Graphviz | full-module | 1.000 [0.829, 1.115] | 3/8 | 1.015 [0.467, 1.136] | 1.032 |
| Graphviz | entry-filtered | 0.887 [0.809, 1.139] | 7/8 | 0.952 [0.609, 1.818] | 1.055 |
| SQLite | full-module | 0.989 [0.413, 2.036] | 6/8 | 1.096 [0.621, 2.650] | 0.973 |
| SQLite | entry-filtered | 1.020 [0.743, 1.194] | 4/8 | 0.981 [0.877, 1.114] | 1.047 |
| Lua | full-module | 0.982 [0.872, 1.302] | 6/8 | 1.229 [1.126, 1.372] | 0.877 |
| Lua | entry-filtered | 1.043 [0.603, 1.094] | 6/8 | 1.012 [0.929, 1.092] | 1.041 |

Identical-binary A/A time ratios fall outside ±5% in 52 of 80 pairs;
the smallest and largest control ratios are 0.413 and 3.230. This
directly demonstrates substantial timing variation in these
measurements without a source difference. Control RSS ratios are far
narrower (0.943–1.079 across all pairs). It does not identify the
cause of each time outlier and does not justify dropping any earlier
performance results.

Full-module candidate distribution in the adjacent A/B pairs:

| Input | Throughput MB/s median [min, max] | RSS / Wasm median [min, max] | RSS ≤20 observations |
|---|---:|---:|---:|
| MicroPython | 16.73 [12.91, 19.01] | 13.124 [12.842, 13.512] | 8/8 |
| QuickJS | 18.13 [9.42, 19.35] | 14.143 [13.526, 14.550] | 8/8 |
| Graphviz | 19.44 [14.88, 22.32] | 10.567 [10.038, 10.666] | 8/8 |
| SQLite | 14.20 [5.15, 14.75] | 14.279 [13.471, 14.610] | 8/8 |
| Lua | 12.94 [12.10, 13.88] | 20.530 [19.865, 21.046] | 1/8 |

The candidate's generation speed medians still meet the initial
10 MB/s objective and output sizes remain unchanged. However Lua's
median peak RSS is 20.530×, with only one of eight trials within 20×;
its baseline median is 23.342× and paired peak ratio is 0.877. All eight
Lua paired times are longer (ratios 1.126–1.372, median 1.229).
MicroPython and SQLite full-module paired time medians are also 1.075
and 1.096. The earlier isolated and combined experiments remain
recorded. The current worker-count-only policy is not accepted: this
additional run misses Lua's initial RSS median objective and the
candidate's provisional paired-time limits (≤1.05 for non-Lua scopes,
≤1.10 for initial Lua improvement). The provisional limits guide
candidate selection and do not change the original initial or long-term
numeric objectives. When the identical-binary scatter is this large,
a ratio near the limit cannot establish a reliable improvement.

A lower-risk follow-up is to vary live batch size separately from
worker concurrency, rather than rewriting the whole scheduler. A
[static schedule-count model](performance-data/b35701a0/README.md#static-batch-model)
replays encoded body lengths and existing batch limits, not measured
speed or allocation. On Lua with the same inputs, the nine-worker
baseline has three parallel batches and models 27 worker creations,
with a maximum 258,072 encoded bytes per batch; the four-worker
experiment has six batches, models 24 creations and a maximum 127,076
encoded bytes. A hypothetical five-worker policy with a 128-body batch
cap keeps the six batches and the same 127,076-byte maximum while
modeling 30 creations. This is a testable hypothesis, not an implemented
improvement. Preserve deterministic emission and validation error
order, explicit worker behavior, resource bounds, generated runtime
and proof obligations when evaluating it.

### Independent automatic live-batch cap, experiment B1

A follow-up isolated worker concurrency from batch size. Baseline
main `317c3249231c524f42c21faf7ae8868b1892995ddf9efeeca56d10f81c9413af`
(local equivalent `e1beb99500c5e38a41998d540fe7c48b2c16fcb5913eb882bbbd6d56f7c82630`,
tree `5ba0b2166edcde9bd02e6372b1e1e9f0df3f20e052f3eba5c2b3edee23f74454`)
includes the WASI socket-ABI validation change. Experimental patch
`e6875067ca3c881529501dbc5314066123fa7028ff23ec161982248cf7b5aec7`
was actually evaluated from same-path checkout
`9a912b8356d77b23dd768962c0675b50cf69e19fc9bedf4947c4566d074e9476`,
identical tree
`cbbe7a1aa799737005d11c85db6996f54c075c3970625cc59f08c22fa2ee02ee`.
Only the scheduler selection and two source files plus output test
differ from the new baseline. Existing automatic worker concurrency is
unchanged. For automatic requests with encoded body-byte sum in the
inclusive 128–512 KiB window, body count and encoded bytes per batch
are capped at 128 bodies and 128 KiB respectively. Explicit worker
arguments and other size regions retain the previous limits. A body
larger than the byte cap remains a singleton. The size window is an
empirical test policy, not a proven optimal threshold.

Both actual compiler builds used the same previously established
locked offline release flags and normal Cargo recompile in the same
worktree following real Git source changes. The baseline root compile
took 1m 11s and candidate root compile 1m 10s, with distinct binary
hashes; the prior baseline's independent executable and each previous
measurement receipt were retained. The new independent baseline copy
SHA-256 is
`fbf8c91bd8411a6f17fbd01a7c8f981bcd9c328b06e40a573a6201edefdc6202`
and actual B1 binary SHA-256 is
`161f27c9cbb5418bbbe5cba11caf0c1e055ac5e340e1cac50610c4285784ec03`.
The [actual root build receipts and raw data](performance-data/b35701a0/README.md#independent-live-batch-b1)
bind source, binary and flags. This uses real root recompilation, not
the previously rejected false-Fresh result.

The same adjacent randomized A/A and A/B protocol ran with seed
20270101, 20 unmeasured warmups, eight rounds, balanced orientations,
five pinned workloads and two scopes. All 320 timed observations,
160 adjacent pairs and 32 strict report validators completed without
exclusion. All 16 complete output tree comparisons outside timing
agreed across baseline and B1 (all default full and filtered scopes,
Lua explicit 1, 4 and 9 workers in both scopes).

| Input | Scope | A/A time median [min, max] | A/A outside ±5% | A/B time median [min, max] | A/B peak ratio median |
|---|---|---:|---:|---:|---:|
| MicroPython | full-module | 0.989 [0.389, 1.442] | 6/8 | 1.068 [0.795, 2.688] | 0.973 |
| MicroPython | entry-filtered | 1.019 [0.832, 1.662] | 5/8 | 0.937 [0.859, 1.159] | 0.962 |
| QuickJS | full-module | 1.059 [0.870, 1.190] | 6/8 | 0.989 [0.839, 2.190] | 0.972 |
| QuickJS | entry-filtered | 1.037 [0.926, 1.972] | 6/8 | 0.980 [0.809, 1.196] | 0.972 |
| Graphviz | full-module | 1.003 [0.391, 1.194] | 4/8 | 1.038 [0.841, 1.362] | 0.956 |
| Graphviz | entry-filtered | 1.051 [0.883, 1.240] | 6/8 | 0.935 [0.618, 1.013] | 0.938 |
| SQLite | full-module | 0.986 [0.884, 1.595] | 6/8 | 0.976 [0.618, 1.603] | 0.989 |
| SQLite | entry-filtered | 0.914 [0.805, 2.562] | 7/8 | 0.974 [0.732, 1.203] | 0.953 |
| Lua | full-module | 0.940 [0.719, 1.315] | 7/8 | 1.150 [0.924, 2.582] | 0.853 |
| Lua | entry-filtered | 0.984 [0.794, 1.137] | 4/8 | 1.230 [0.766, 1.410] | 0.915 |

Candidate full-module results:

| Input | Throughput MB/s median [min, max] | RSS / Wasm median [min, max] | RSS ≤20 observations |
|---|---:|---:|---:|
| MicroPython | 15.56 [6.78, 19.72] | 13.506 [13.157, 13.776] | 8/8 |
| QuickJS | 17.55 [6.66, 19.20] | 14.977 [14.476, 15.212] | 8/8 |
| Graphviz | 19.46 [14.17, 21.97] | 9.960 [9.734, 10.158] | 8/8 |
| SQLite | 14.96 [6.97, 16.28] | 14.707 [14.304, 15.006] | 8/8 |
| Lua | 13.10 [6.38, 15.95] | 20.192 [19.723, 20.857] | 2/8 |

The A/A control again shows broad time variability (57 of 80
ratios outside ±5%, range 0.389–2.562); its RSS ratios span
0.946–1.063. This candidate reduces Lua's median peak from 23.512×
to 20.192×, paired median peak ratio 0.853, but still misses the
initial 20× RSS median objective; only two of eight observations
are ≤20. Lua's full-module paired time median is 1.150 and filtered
median 1.230, above the provisional 1.10 limit, and MicroPython
full-module paired time median 1.068 exceeds the provisional
non-Lua 1.05 limit amid the substantial control variability.
All five full-module speed medians reach 10 MB/s, but not all
samples do. Full-module source-size ratios are unchanged within
pairs (11.155, 10.811, 9.517, 11.461, 9.499), and the longer-term
throughput/RSS/size objectives remain open. B1 is not accepted. Keep
all observations along with the earlier rejected experiments rather
than selecting favorable trials. A separate five-worker experiment
with identical small-batch caps can test concurrency separately;
it must pass the original objectives and controlled performance,
correctness and proof gates before adoption.

Separately, the exact B1 candidate passed all 32 selected ordinary
release tests: three partition tests (window boundaries, explicit
limits, oversized singleton and contiguous batch checks), five
output tests, 22 runtime tests and two exact generated CLI tests
for FuelExhausted and DeadlineExceeded. The new output test actually
constructs a module in the automatic size window with invalid bodies
after the first capped batch, and checks that default and explicit
worker choices produce the same first error while preserving existing
output and removing the staging marker. This subset passed but does
not change the B1 performance rejection, substitute for the full
suite, or establish general compiler proof. See the
[exact B1 focused receipt](performance-data/b35701a0/README.md#b1-selected-release-tests).

### Independent small-module worker ceiling, experiment B2

The second live-batch experiment uses exactly B1's automatic
128–512 KiB size window, 128-body cap and 128 KiB encoded-byte
batch cap. Its only source change relative to B1 is to cap
automatically selected workers at five *within that window*. The
explicit-worker policy and out-of-window automatic policy do not
change. Source-only patch
`78356ee3f135d1f8837a7d1cdd12b26b785ced76a15b00210d836ffce10c3d63`
has the same exact tree
`f15479fd7f753a8ae975e74fe0c1450778dc1ee06d05b29935bff7a64f997447`
as actual evaluation commit
`bfc4d69a13a70b8e151cb0814c5be0852c863ccb5ddf41d90354a4dfcb1a1c21`;
the post-WASI baseline is unchanged. The B1 release executable
was separately copied and its SHA-256 preserved before the real
one-file source cherry-pick and root Cargo recompile at the same
path. The actual B2 release build completed in 1m 12s, with distinct
SHA-256
`b8135b0975a66377d4c51a6be92362c297747e669abb4c2950d19d2c29b9c7fd`.
Both previous baseline copies and exact B1 binary remained unchanged.
See the [build receipt and complete raw results](performance-data/b35701a0/README.md#independent-worker-ceiling-b2).

The same A/A baseline control and A/B candidate acceptance protocol
was prespecified, with seed 20270102, eight rounds and balanced arm
orientations. An extra tagged family of adjacent B1/B2 Lua-only pairs
uses the exact B1 executable to isolate the one concurrency change in
the same timing window. Thus 352 timed rows in 176 pairs comprise
320 standard A/A and A/B rows plus 32 direct B1/B2 rows; 22 non-timed
warmups completed. All 32 strict ten-row standard report validators
passed; the direct Lua rows independently passed exact input,
argument, metric arithmetic and paired size checks. No observations
were excluded. The 16 full output-tree comparisons against the exact
baseline all matched and their receipt digest is identical to B1's
on the same baseline.

| Input | Scope | A/A time median [min, max] | A/A outside ±5% | A/B time median [min, max] | A/B peak ratio median |
|---|---|---:|---:|---:|---:|
| MicroPython | full-module | 0.990 [0.661, 2.457] | 6/8 | 1.021 [0.406, 1.119] | 0.975 |
| MicroPython | entry-filtered | 0.985 [0.863, 1.341] | 4/8 | 0.994 [0.814, 1.380] | 0.969 |
| QuickJS | full-module | 1.061 [0.839, 1.552] | 6/8 | 0.982 [0.720, 4.042] | 0.991 |
| QuickJS | entry-filtered | 0.999 [0.573, 1.134] | 5/8 | 0.961 [0.525, 1.269] | 0.973 |
| Graphviz | full-module | 1.013 [0.950, 1.185] | 3/8 | 0.992 [0.515, 1.503] | 0.992 |
| Graphviz | entry-filtered | 0.868 [0.655, 1.458] | 7/8 | 1.008 [0.771, 1.035] | 0.979 |
| SQLite | full-module | 0.992 [0.677, 1.188] | 3/8 | 0.995 [0.872, 1.661] | 1.009 |
| SQLite | entry-filtered | 0.964 [0.850, 1.022] | 3/8 | 0.966 [0.543, 1.159] | 0.969 |
| Lua | full-module | 1.005 [0.920, 1.141] | 5/8 | 1.136 [0.880, 1.656] | 0.815 |
| Lua | entry-filtered | 0.942 [0.784, 1.053] | 5/8 | 1.034 [0.752, 1.320] | 0.900 |

Full-module B2 results:

| Input | Throughput MB/s median [min, max] | RSS / Wasm median [min, max] | RSS ≤20 observations |
|---|---:|---:|---:|
| MicroPython | 16.87 [15.05, 18.94] | 13.422 [12.922, 13.784] | 8/8 |
| QuickJS | 17.61 [4.60, 19.35] | 14.959 [14.476, 15.706] | 8/8 |
| Graphviz | 17.71 [12.32, 20.81] | 10.140 [9.815, 10.424] | 8/8 |
| SQLite | 13.82 [8.98, 16.82] | 14.673 [14.385, 15.326] | 8/8 |
| Lua | 13.26 [9.16, 15.50] | 19.215 [18.549, 19.739] | 8/8 |

For the direct Lua-only B1/B2 pairs, the full-module paired median
time ratio is 0.971 (range 0.751–1.276) and peak ratio 0.912
(range 0.887–1.001); entry-filtered median time ratio is 0.850
(range 0.482–0.917) and peak ratio 0.922 (range 0.888–1.030).
All eight direct filtered time ratios are below one. These checks
demonstrate this experiment's measured improvement over B1, not a
general guarantee.

All five B2 full-module medians meet the initial speed, RSS and
source-size targets; all 40 full-module RSS samples are ≤20, including
Lua's 19.215 median and 19.739 maximum. All four non-Lua workloads
also meet the provisional ≤1.05 paired median time limit for both
scopes. Lua's full-module paired time median is 1.136, however, above
the provisional ≤1.10 adoption limit; its filtered time median is
1.034. Some full-module speed samples remain below 10 MB/s. The A/A
same-binary control retains large variability (47 of 80 ratios outside
±5%, range 0.573–2.457; Lua full control 0.920–1.141). A/A variability
makes a near-limit result uncertain, not permission to relax the
limit or omit unfavorable trials. B2 is held pending further
reproducibility and phase-level evidence. The longer-term speed,
RSS and size goals remain open. The exact B2 candidate separately completed all 32 selected ordinary
release tests: partition 3 (including the five-worker-only size window
test and oversized/contiguous batch checks), output 5 (including the
actual late validation error across the capped module), runtime 22
and actual generated CLI FuelExhausted/DeadlineExceeded 2. See
[the B2 test receipt](performance-data/b35701a0/README.md#b2-selected-release-tests).
The measured release binary hash was unchanged. These passes do not
substitute for full-suite or general proof obligations, or resolve the
performance adoption gate.

### Independent B2 repeat, unchanged binaries

After the exact selected B2 tests passed, the same three measured
release binaries (post-WASI baseline, B1 and B2) were rerun. The
driver's only change is the independently prespecified schedule seed
20270103 rather than 20270102; the sources, binary hashes, five
pinned inputs, arguments, warmup policy, balanced pair treatment and
metrics are unchanged. All 352 timed rows in 176 adjacent pairs,
22 non-timed warmups, 32 strict ten-row report sets and the 32
direct Lua row checks succeeded without exclusions. All 16 complete
output trees matched, and the tree receipt digest is identical to
both prior B1 and B2 results. See the
[complete independent repeat](performance-data/b35701a0/README.md#independent-b2-repeat).

| Input | Scope | A/A time median [min, max] | A/A outside ±5% | A/B time median [min, max] | A/B peak ratio median |
|---|---|---:|---:|---:|---:|
| MicroPython | full-module | 0.953 [0.704, 1.076] | 5/8 | 1.018 [0.595, 1.241] | 1.030 |
| MicroPython | entry-filtered | 0.989 [0.940, 1.239] | 5/8 | 0.954 [0.870, 1.082] | 1.049 |
| QuickJS | full-module | 1.000 [0.879, 1.310] | 5/8 | 1.011 [0.856, 1.338] | 1.018 |
| QuickJS | entry-filtered | 1.118 [0.929, 1.475] | 5/8 | 0.953 [0.904, 2.369] | 1.058 |
| Graphviz | full-module | 1.016 [0.435, 1.525] | 5/8 | 0.976 [0.926, 1.102] | 1.026 |
| Graphviz | entry-filtered | 0.948 [0.853, 1.486] | 5/8 | 0.932 [0.737, 1.030] | 1.057 |
| SQLite | full-module | 1.090 [0.881, 1.294] | 6/8 | 0.996 [0.258, 1.070] | 1.032 |
| SQLite | entry-filtered | 1.009 [0.778, 1.193] | 4/8 | 0.997 [0.839, 1.075] | 1.070 |
| Lua | full-module | 1.049 [0.915, 1.101] | 5/8 | 1.149 [1.007, 1.485] | 0.891 |
| Lua | entry-filtered | 1.013 [0.885, 1.360] | 2/8 | 1.055 [0.905, 1.306] | 1.086 |

Repeat full-module B2 results:

| Input | Throughput MB/s median [min, max] | RSS / Wasm median [min, max] | RSS ≤20 observations |
|---|---:|---:|---:|
| MicroPython | 17.90 [14.08, 18.71] | 13.912 [13.600, 14.238] | 8/8 |
| QuickJS | 17.81 [14.41, 19.23] | 15.407 [15.020, 15.670] | 8/8 |
| Graphviz | 21.08 [14.76, 22.11] | 10.524 [10.294, 10.786] | 8/8 |
| SQLite | 15.34 [13.26, 16.32] | 15.115 [14.840, 15.322] | 8/8 |
| Lua | 13.91 [8.90, 14.62] | 20.282 [19.487, 21.046] | 1/8 |

The prior run's all-40 RSS result did **not** reproduce. This repeat
has 33 of 40 full-module RSS observations at or below 20×, with
Lua median 20.282 and range 19.487–21.046 (1/8 observations within
20×). Across both separate runs, 9/16 Lua candidate full-module
RSS observations meet 20×; pooling cannot erase the repeat's
failed median objective. Lua's full-module paired time median is
1.149 [1.007, 1.485], above 1.10 all over again, and each of the
eight candidate time observations was longer than its paired
baseline. The other four full and filtered paired time medians
are within 1.05. A/A control time ratio variability remains
substantial (47/80 outside ±5%, overall range 0.435–1.525).
Lua's own full-module A/A time ratios are 0.915–1.101 in this run.

Direct B1/B2 Lua ratios in the same repeat: full median time
0.961 and median RSS 0.991; filtered median time 0.933 and
median RSS 1.084. Thus the previous direct B1/B2 RSS improvement
is not reproduced cleanly, even though direct time medians remain
below one. These measures motivate phase-level attribution rather
than another arbitrary worker-count adjustment. **B2 is not
accepted**: it misses the initial Lua RSS median in the repeat
and the provisional Lua full time limit in both independent runs.
All earlier observations are retained, the numerical goals are
unchanged, and the longer-term objectives remain unmet.
The selected ordinary 32-test success and deterministic tree
matches do not resolve the performance or formal gates.

### Observed Lua generation phases (instrumented diagnostic only)

Because neither the worker-cap policy nor B1 or B2 satisfied the
controlled adoption gates, a separate local compiler instrumented
generation phases under three exact scheduler policies. Its source
patch `e9445cd665b9c3b57d4417cee437b1881d57d488bf61f40b8a3b9ce55b2aa44c`
was actually built from
`0f0244d9ec7819c11d18d7df7b740c3a2b2ec6b6a0ceb6fcd18ac4e25e7786fd`,
identical tree
`f82e4116065d96353fb55766e17eb6ab2930df9774650f163b39b68910f89704`.
The actual root recompile took 1m 16s. This diagnostic binary has
SHA-256
`d3dfe8f68f2c8246d9bc6c2362153789e5d3bec694e97713c36b8a6f8b13756e`;
all three exact measured production-like experiment binaries and the
older baseline binary were retained separately. The driver checks the
source, binary and build-receipt identities.

The instrumented process records `Instant` and Linux procfs memory
snapshots before/after parsing, planning, lower-batch selection and
execution, output emission and commit. It counts selected workers,
encoded batch bytes and retained finished function-code string
lengths and capacities. Retained string capacity is an allocation
indicator, not an allocator census. No production runtime code or
emitted source was changed; each instrumented output must match its
exact production reference tree. The
[diagnostic raw evidence and source patch](performance-data/b35701a0/README.md#lua-generation-phase-diagnostic)
cover the initial failed measurement validation and the full rerun.

The first attempt completed all six production reference output
trees and the first matching diagnostic tree, then exited 1 because
the driver incorrectly assumed sampled procfs VmHWM was monotonic.
The first B1 full-module trace shows 7652→7456 KiB from
after-lower to after-emit. The upstream
[Linux v6.18 procfs source](https://github.com/torvalds/linux/blob/v6.18/fs/proc/task_mmu.c)
computes its status high-water value using stored high water and the
current RSS counters and documents inconsistent snapshots;
[the official Linux man page](https://man7.org/linux/man-pages/man5/proc_pid_status.5.html)
also describes these counters as inaccurate. This is evidence against
the assumed measurement invariant, not proof of the precise reason
for this particular decrease. The failed trace remains intact.
The second driver retained all decreases, reports only sampled
maxima, requires the phase and required field data, and records
wait4 resource usage for the *instrumented* process separately.

Using the unchanged diagnostic binary, same seed and the full
five-round three-policy/two-scope schedule (30 runs), all six actual
production reference output trees and all 30 diagnostic output
trees matched. There were 930 raw phase events, including seven
observed VmHWM decreases in seven full-module runs (two B1 and
five B2), none discarded. The sampled HWM and wait4 peak can differ;
neither the instrumented phase timings nor these instrumented peak
numbers are the official ordinary compiler performance gate.

Full-module diagnostic medians (all sizes in bytes or KiB as stated):

| Policy | Batches | Selected worker assignments | Peak encoded batch bytes | Retained code capacity bytes | Retained code length bytes | Max sampled anon KiB | Max sampled file KiB | Max sampled HWM KiB | Diagnostic wait4 peak KiB | Lower phase ms (instrumented) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| baseline | 3 | 27 | 258072 | 4042450 | 2430144 | 7148 | 5216 | 12444 | 11700 | 16.85 |
| b1 | 6 | 54 | 127076 | 1883472 | 1191361 | 5560 | 5216 | 10756 | 10644 | 22.43 |
| b2 | 6 | 30 | 127076 | 1883472 | 1191361 | 4884 | 5216 | 10396 | 10396 | 24.08 |

Entry-filtered diagnostic medians:

| Policy | Batches | Selected worker assignments | Peak encoded batch bytes | Retained code capacity bytes | Retained code length bytes | Max sampled anon KiB | Max sampled file KiB | Max sampled HWM KiB | Diagnostic wait4 peak KiB | Lower phase ms (instrumented) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| baseline | 3 | 27 | 258072 | 24150 | 12183 | 1480 | 5080 | 6556 | 6160 | 2.56 |
| b1 | 6 | 54 | 127076 | 24150 | 12183 | 1372 | 5148 | 6488 | 6136 | 4.66 |
| b2 | 6 | 30 | 127076 | 24150 | 12183 | 1336 | 5148 | 6484 | 6144 | 3.18 |

The actual batch lengths match the earlier static schedule model.
Full-module peak retained capacity falls from 4,042,450 to
1,883,472 bytes, with the maximum per-batch slack (capacity minus
length) declining from 1,612,306 to 754,576 bytes. The observed
anonymous RSS decreases under both bounded policies, while sampled
file-backed RSS remains around 5,216 KiB. Before lowering, median
sampled HWM is already 5,952/5,900/5,964 KiB. Much of the measured
RSS growth is associated with lowering and retained results; RSS
can stay high after emission, and the sampled first peak sometimes
occurs before commit rather than within worker execution. This
does not establish exact allocator attribution or show that all
capacity slack is resident/reclaimable. The diagnostic full lower
phase is longer under the six-batch policies, but the times include
logging and host variation. The entry-filtered policy retains only
24,150 code-capacity bytes under all three schedules, yet additional
batch/worker scheduling is still visible in the diagnostic times.

A targeted next experiment retains the original parallelism and
batch limits and compacts completed generated strings with meaningful
capacity slack before retaining their results. The phase data give
a specific testable resource hypothesis without another worker-count
or batch-threshold search; actual allocator release and elapsed
time must be measured, not assumed. First compare diagnostic-only
capacity, sampled RSS and wait4 peak with equivalent output trees;
if promising, compile an ordinary candidate and independently
apply the original controlled numeric gates. The pre-lowering and
file-backed footprint also makes clear that batch work alone is
unlikely to establish the long-term 5× RSS objective on the
520,025-byte Lua input; process footprint remains a separate
investigation. Previously failed ordinary candidate gates and all
raw results remain unchanged.

### Independent finished-string compaction diagnostic

The phase measurements above motivated a new diagnostic experiment:
retain the original worker concurrency and batch limits, but shrink
completed generated code strings with meaningful unused capacity
before their results are retained. Eligibility is restricted in this
experiment to automatic full-module generation with encoded
function-body bytes in the inclusive 128–512 KiB window; a finished
string is trimmed only if slack is at least 4096 bytes and at least
one quarter of the used length (rounded up). These are prespecified
experimental criteria, not an asserted optimum, and explicit workers
and filtered generation remain unchanged.

A new **diagnostic-only** binary has both baseline and compact
policies in the same instrumented source. Source patch
`8f78b0914cde3448a00cce6e83390813f784365d3fc9cec308d5be49ad78ef30`
was built from actual eval
`b9b42dde4362f8987dbb964989773289be73c3132520ecd05e7dba7887e3271e`,
identical tree
`2504a376b5fee72508b47ac91275b531ebf17fa4d0e666e341b2af62c44a303b`.
The previous phase diagnostic executable was independently preserved;
the actual root recompile took 1m 09s and new diagnostic binary
SHA-256 is
`0b1be9700cb7b80818a22d86e8bc9fa16f0e5e0dcb0229b1a8600007974ef89a`.
The [raw compaction phase results and build receipt](performance-data/b35701a0/README.md#independent-compaction-phase-diagnostic)
also bind the exact unchanged production baseline. Two actual
production Lua reference trees (full and filtered) and all 32
diagnostic emitted trees matched. The experiment used seed 20270105,
eight balanced adjacent pairs for each of two scopes, and all 736
phase samples retained. There were no HWM decrease observations in
this particular set; the driver still records them if present.

Full-module results (instrumented, not the ordinary performance gate):

| Quantity | Baseline policy | Compact policy |
|---|---:|---:|
| Batches / selected worker assignments | 3 / 27 | 3 / 27 |
| Peak encoded batch bytes | 258,072 | 258,072 |
| Strings trimmed (total) | 0 | 240 |
| Total selected string capacity before trim (bytes) | 0 | 5,062,366 |
| Total selected string capacity after trim (bytes) | 0 | 2,820,814 |
| Total selected capacity saved (bytes) | 0 | 2,241,552 |
| Peak retained code length (bytes) | 2,430,144 | 2,430,144 |
| Peak retained code capacity (bytes) | 4,042,450 | 2,805,240 |
| Median max sampled anonymous RSS (KiB) | 7,268 | 6,560 |
| Median max sampled HWM (KiB) | 12,258 | 11,776 |
| Median diagnostic wait4 peak (KiB) | 11,728 | 11,168 |
| Median instrumented lower phase (ms) | 22.46 | 23.64 |

The eight full-module paired diagnostic wait4 peak ratios are all
below one, with median 0.947 [0.894, 0.981]; retained code capacity
ratio is 0.694 in every pair. The instrumented whole-process time
ratio is 1.046 [0.738, 1.240] and lower-phase ratio 1.090
[0.727, 1.388]. Filtered generation is a negative control here:
no strings are trimmed, retained capacity is identical, paired
diagnostic peak ratio 0.990 [0.967, 1.067] and time ratio 1.042
[0.778, 1.344]. Neither the instrumented timings nor peaks are
acceptable as ordinary compiler performance observations.

This establishes an actual reduction in completed-string retained
capacity and a consistent reduction in the instrumented process
peak under the original scheduler, rather than assuming allocator
shrink releases resident memory. The reduction is modest and the
instrumented median 11,168 KiB still exceeds 20× on Lua. Ordinary
performance and independent repeatability remain necessary. A
normal, limited source candidate with the same compaction criterion
and original worker/batch behavior can be evaluated without the
diagnostic policy switches or logging; it must pass the unchanged
controlled full/filtered generation gates, output identity,
focused regressions and formal obligations before adoption. The
prior unsuccessful worker-count/batch experiments and long-term
objectives remain part of the record.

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

Later [AOT experiments](aot.md) measure separate changes to leaf frame checks, fuel accounting, and counted loops against wasm2c.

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

Each comparison profile reports `native_c_build` with wall time (`ms`), peak RSS
(`peak_kib`), and executable size (`executable_bytes`). It measures one compile
and link of the hand-written C reference with `CC -std=c11 -O3` into the fresh
profile directory. The translated guest's `build` instead measures Cargo's
release build in a fresh target directory, including its Rust harness. The
builds use different toolchains and inputs. The external runtime timings
exclude both builds.

```sh
python3 -m venv target/perf-env
. target/perf-env/bin/activate
python3 -m pip install wasmtime==51.0.0
RUSTUP_TOOLCHAIN=ohm IGATA_COMPARE=1 bash scripts/perf.sh balanced
```

The script assembles the combined WAT once and supplies the same Wasm binary to Igata, Node's V8 and Wasmtime. The report includes that binary's SHA-256 digest. The C11 reference uses unsigned 32-bit arithmetic and `-O3`. Every implementation executes the same seed sequence, loop counts, warm-ups and retained ring state. Any result mismatch fails the command, including a mismatch during warm-up.

The comparison report includes `external_p50_ratio` for each kernel.
`igata_over_native_c` and `igata_over_wasmtime` divide Igata's nearest-rank
p50 elapsed time by the reference's p50 before rounding. A zero reference
p50 yields `null`. The report retains the absolute timings for each engine.
The engines run in succession with the same input sequence, so the ratios
compare separate medians. Wasmtime includes a Python binding call per sample,
and the engines use different metering and optimization policies. Interpret
the ratios per kernel and profile on the host measured.

One Linux x86-64 run with 101 measured samples of 50,000 iterations each produced these medians in nanoseconds per iteration. The compilers were Ohm 1.100.0-18 and GCC 14.2.0. The engines were V8 13.6.233.17-node.66 and Wasmtime 51.0.0. The input binary was 259 bytes.

| Kernel | Igata balanced | Native Rust | Native C | V8 | Wasmtime via Python |
|---|---:|---:|---:|---:|---:|
| Mix | 1.580 | 1.477 | 1.441 | 1.427 | 2.014 |
| Ring | 3.239 | 2.571 | 2.379 | 2.431 | 3.692 |
| Calls | 4.040 | 0.594 | 0.577 | 0.589 | 3.015 |

These are end-to-end loop timings with one host-to-guest call per sample. The Wasmtime column includes Python binding overhead, amortized over the loop. Guest instantiation and engine compilation are excluded. Engine defaults differ from Igata's budget checks. Native and JIT compilers may inline or simplify the calls loop. All measurements came from the same shared host in successive runs. Differences in scheduler load, runtime overhead and optimization policy prevent drawing universal engine rankings from this sample.

## LLVM pass timing diagnostics

For a generated guest, run `scripts/llvm-pass-diagnostics.py GUEST/Cargo.toml REPORT_DIR`
from the same working directory and with the same toolchain and linker settings
as the ordinary build. Supply a new report directory under an existing parent.
The helper builds in release mode with one Cargo job and a fresh target directory.
It replaces the outer `RUSTC_WRAPPER` for this run and preserves Cargo's Rust flags
and workspace wrapper. It asks rustc's bundled LLVM for pass timing reports with
`-C llvm-args=-time-passes`. LLVM support and report formatting can vary by
toolchain. A failed build or missing report exits with an error.

The helper saves raw rustc diagnostics and a Cargo log in the private report
directory. These files can contain local paths and build messages. The JSON on
stdout counts successful report-producing invocations without including raw
diagnostics. Keep the report directory private and record the toolchain version
alongside it. LLVM pass timings can overlap across codegen units. Use the raw
reports to investigate expensive passes and the separate uninstrumented build
to measure overall build wall time and peak RSS.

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

## Scalar and contiguous loops

The [optimization audit](optimization-audit.md) lists which techniques apply
to this runtime and which checks they must preserve. To reproduce the
generated release kernels on a Linux GNU host with mold and cached crates:

```sh
RUSTUP_TOOLCHAIN=ohm bash scripts/perf-passes.sh
```

Set `IGATA_BIN` to a previously built translator to compare revisions.
`IGATA_SIZE_MODULE` adds a body-size measurement for another Wasm module.
These experiments used Ohm 1.100.0-18 on shared Linux x86-64 hardware.
Each number is a median over 101 guest invocations after three warmups,
in nanoseconds per iteration. The two measurements in a cell come from
separate runs. The last column includes the integer unary and constant
divisor changes. For subsequent top-tested loop and self-tail changes see
the [external comparison](#isolated-translator-comparison). There is no timing requirement in the correctness suite.

| Loop | Earlier | Expression, tail and slice passes | Unary and divisor passes | Checksum |
|---|---:|---:|---:|---|
| Self-tail call | 23.8306 / 22.9096 | 10.8518 / 10.5212 | 11.1707 | `474e0160` |
| Scan | 4.1426 / 3.8668 | 3.7202 / 4.0157 | 3.9157 | `474e0160` |
| Arithmetic | 2.7301 / 2.6230 | 2.8302 / 2.6511 | 2.8062 | `efbae5fa` |
| Copy | 3.6492 / 3.4965 | 0.2065 / 0.2129 | 0.1440 | `5293744a` |
| Fill | 2.3549 / 2.3022 | 0.0965 / 0.1253 | 0.0714 | `bdef86d4` |
| Wrapping sum | 2.2647 / 2.2797 | 0.1703 / 0.1615 | 0.1390 | `1ba24a80` |

The first three loops run 100,000 iterations. The others process 8,000
elements in a single 64 KiB page. Each result and the entire memory image
are checked against independent Rust computations outside the timer.
Scan and arithmetic showed no consistent improvement. Generated body
source shrank from 3,373 to 2,633 bytes for the scalar fixture. Guarded
slice operations increased the contiguous fixture from 2,709 to 4,013
and then 4,027 bytes. On the Lua module below, combined `src/part*.rs`
size fell from 3,713,700 to 2,792,244 and finally 2,784,760 bytes.

The original pass recognized contiguous patterns in private memory32 for slice
operations. The guard checks the span, remaining fuel and harmful forward
overlap. An interruptible batch covers at most 64 trips or 1,024 instructions,
whichever is smaller. Falling back to scalar execution preserves the first trap
and all earlier writes. The original [regression tests](../tests/optimizer.rs)
compared 5,700 paired executions over different offsets, lengths and fuel budgets.
They also cover host-truncated memory and binary16 operations that look
like f32 accesses during validation but touch only two bytes.

### Checked memory64 batches

The pass handles private memory64 with 64-bit pointer increments and
a 32-bit countdown. Forward fills also recognize a 64-bit countdown
when the loop decrements by one and tests the full result with
`i64.eqz; i32.eqz; br_if 0`. The two tests count toward the fuel cost.
The `memory64_fill_preserves_wide_countdown` test compares the emitted
loop with a scalar control for zero and large counts, partial writes,
polling and fuel exhaustion. The guard
uses the full pointer and displacement. A saturating effective address
or an incomplete span fails the check before conversion to a host
slice index. Shared memories use scalar access for these fills.

The `contiguous64` fixture in `scripts/perf-passes.sh` processes the
same 8,000 elements and uses the same reference driver as memory32.
The order was scalar, batched, batched, scalar on the same shared host.
Each run used Ohm and mold, three warmups and 101 measured calls per
kernel. Results are medians in nanoseconds per iteration.

| Loop | Scalar memory64 | Batched memory64 | Checksum |
|---|---:|---:|---|
| Copy | 2.1006 / 2.0831 | 0.1653 / 0.1415 | `5293744a` |
| Fill | 1.6663 / 1.7139 | 0.0914 / 0.0739 | `bdef86d4` |
| Wrapping sum | 2.2045 / 2.6765 | 0.1051 / 0.0965 | `1ba24a80` |

Generated body source grew from 2,038 to 3,988 bytes. Another 7,980
paired executions in [the optimizer suite](../tests/optimizer.rs)
compared results, traps, fuel and page contents, including addresses
above 4 GiB and overflowing effective addresses. The allocated page
is 64 KiB. These tests exercise rejection of large invalid pointers
and do not measure throughput on multi-gigabyte allocations.

## Integer comparisons and products

```sh
cargo +ohm test --offline --locked -j1 --test native_simd -- generated_compare_loop --ignored --nocapture
```

This second generated SIMD kernel combines unsigned 32-bit lane comparison,
absolute value, multiplication, XOR and wrapping subtraction. Each build
returned checksum `0x400f7f9c6dfb3f6f`. Values below are median nanoseconds
per iteration over 11 calls of 500,000 iterations on x86-64 with SSE2.

| Experiment | Portable | With `native-simd` |
|---|---:|---:|
| Generic evaluator | 241.078 | 277.785 |
| Constant operation selection and hardware paths | 166.457 | 9.781 |
| Force inline scalar operations | 120.976 | 10.099 |
| Also force inline packing | 109.246 | 10.994 |
| Retained packed portable arithmetic and hardware paths | 11.137 | 11.538 |

Packed portable operations use per-lane masks to prevent carries from
changing neighboring results. This replaced the force-inline experiments.
SSE2 uses partial products for wrapping 32-bit and 64-bit lane multiplication.
The final measurements do not establish a winner between the two paths.
The test matrix checks 77 integer operations on 1,024 generated inputs
each against scalar lane arithmetic, plus generated code for those operations
and seven bitwise and boolean operations. A later [macOS ARM64 run](https://github.com/mkusaka/igata/actions/runs/52806158884/job/163455816666)
verified NEON availability, hardware and portable lane agreement, SIMD
against V8 and the generated guest's high bits and traps. The native
register operations introduce
no unchecked guest memory accesses.

## Cold packages

In balanced release builds with both `--hot-funcs` and `--split-crates`,
the compiler can reserve separate packages for cold code when both classes
are present. A profile mentioning a duplicate function marks its canonical
body hot. The partitioner distributes packages in proportion to emitted
bytes and balances each class separately. Cargo's per-package release
profile sets `opt-level = "s"` for the cold class. Other profiles retain
their requested optimization level.

```sh
RUSTUP_TOOLCHAIN=ohm IGATA_LUA_PROFILE=1 bash scripts/lua-suite.sh
```

Set `WASI_SDK_PATH` to the WASI SDK directory. With an existing Lua command
module, use `RUSTUP_TOOLCHAIN=ohm bash scripts/perf-lua-profile.sh lua.wasm`.
The harness reports a JSON record for each release variant with the input
Wasm digest and size, conversion wall time and peak RSS, emitted Rust bytes
before adding the driver, and the largest code group's body bytes. Each
variant uses a separate empty Cargo target directory and reports build
wall time, peak RSS and executable bytes. Profile training and verification
calls are outside the measured builds. Fresh build targets can still use
warm filesystem caches.

The current harness also records `runtime.first_instance_init_ns`, the first
`Instance::new` inside the benchmark process after preparing the WASI host.
For command latency, both variants run the same deterministic 50,000-iteration
Lua program in a fresh instance per call. The first three calls warm up the
process. The next 101 checked calls produce nearest-rank p50, p95 and p99
under `runtime.invocation_ns`. This timer covers `_start`, including Lua
command startup and parsing. Process launch, instance creation, host setup and
output verification are outside the invocation timer.

To measure Lua on a GitHub-hosted runner, manually run the CI workflow with
the **Benchmark profiled Lua release builds** input enabled. The upstream
job reuses its verified WASI SDK and the Lua binary built by the ordinary
suite. Pushes, pull requests and manual runs with the input disabled run
the ordinary Lua test suite.

The previously measured Lua 5.4.7 binary built with WASI SDK 35 had SHA-256
`530e8a23a4d5c187be1897e69a8afb926995ca1da1c0e65a2fca3a8e14243889`.
A 2,500-iteration Lua command generated the profile. Both variants used
the same placement in 12 packages, 11 of them cold. The uniform build
removed only the Cargo package overrides. Each run used 24 separate
instances with 50,000 through 50,023 iterations, checking exit status,
empty stderr and stdout against independent Rust arithmetic. Timing covers
the guest invocation. The median omits the first three calls.

| Release build | Fresh build, one job | Executable bytes | Median invocation |
|---|---:|---:|---:|
| Uniform | 131.97 s | 4,731,160 | 36.498 ms |
| Size optimization for cold packages | 126.77 s | 4,255,560 | 40.888 ms |

The smaller executable ran more slowly in this trial. Use the speed
profile when optimizing for runtime. Separately, all 19 upstream Lua
scripts selected by the suite passed on the generated guest.

## Lowering storage

A local release-translator probe with LTO disabled compared compact control
labels and operator reservation against dense labels and geometric vector
growth. It ran five trials of each configuration for each of the five
pinned full-module inputs, with default workers and streaming source
staging in both variants. All 100 generated file trees matched across the
four tested configurations.

| Workload | Baseline peak RSS KiB | Compact labels and reservation peak RSS KiB |
|---|---:|---:|
| Lua | 14,040 | 11,800 |
| SQLite | 14,936 | 13,120 |
| Graphviz | 17,524 | 15,752 |
| QuickJS | 18,776 | 17,892 |
| MicroPython | 16,144 | 15,156 |

These are medians from a contended shared host. The Lua result is still
above the 20× peak RSS target. Timing varied across workloads, so this
probe supports the memory comparison without establishing a throughput
gain.

A follow-up probe stored operand depth at the validator's existing width
and computed full frame offsets at emission. On source revision `79cfff20`
with release LTO disabled, five alternating runs per variant produced
identical file trees for each pinned input. Median peak RSS changed from
11,972 to 11,676 KiB for Lua, 13,676 to 13,228 KiB for SQLite, 15,656 to
14,972 KiB for Graphviz, and 17,612 to 16,988 KiB for QuickJS.
MicroPython rose from 14,612 to 14,668 KiB. Lua remained above the 20×
target, and timing varied across workloads on the shared host.

## Parallel generation

```sh
cargo +ohm build --locked --offline -j1 --bin igata
IGATA_BIN=target/debug/igata python3 -B scripts/perf-workers.py
```

The Python harness uses `wait4` to measure the translator process
and hashes every relative path and file payload outside the timer.
It checks one serial translation against three four-worker runs using
16 output packages. The synthetic module has 128 distinct functions,
with the 20 largest clustered at the start. A Wasm filename may be
supplied to run the same checks on a different module. The report uses
KiB for peak RSS on Linux and macOS. It distinguishes total output bytes
from Rust source bytes. For a binary core module it also reports decimal
MB/s and the ratios of RSS and emitted Rust bytes to input bytes.

| Debug translator | Serial seconds | Serial peak KiB | Four-worker seconds | Highest four-worker peak KiB |
|---|---:|---:|---:|---:|
| Earlier | 2.229 | 77,128 | 1.913 / 1.895 / 1.749 | 80,312 |
| Bounded size-balanced batches | 2.060 | 26,932 | 0.795 / 0.969 / 0.800 | 74,876 |

Within each revision all four outputs matched byte for byte. The trees
were 40,851,581 and 40,851,688 bytes respectively because other runtime
changes landed between builds. The measurements include file generation
and exclude compiling the emitted code. These are debug translator
measurements on a shared machine, not a release throughput estimate.

The scheduler limits a batch to 32 bodies per job and 256 KiB of encoded
input per job capped at 2 MiB. An oversized body runs alone. Small batches
use at most one worker per 4 KiB rounded up. The scheduler assigns larger
bodies first and then restores source order, including the first validation
error. This trades extra scheduling for a smaller peak on large bodies
without spawning a thread per tiny function.

## Matched arithmetic countdown

Run `cargo test --locked --test integer_kernel -- --ignored --nocapture`
to compare the arithmetic loop from `passes.wat` with a scalar control in
one generated release crate. The control reads the decrement from a
parameter set to -1, keeping the Wasm instruction count the same. That
change also affects operand access, so the timing difference includes
more than the loop dispatch cost. Both variants run with an exclusive
cancellation token and with a second live token that forces polling.
Finite budgets exercise the same return or trap and remaining fuel.
The driver checks the recurrence independently and reports the median
of 101 calls per variant after three warm-ups.

## Isolated translator comparison

The [paired harness](../scripts/perf-translators.sh) takes two optional
external executables, WABT 1.0.36 `wat2wasm` and `wasm2rs` 0.8.1. Put
them on PATH or set `WAT2WASM` and `WASM2RS` to their executable paths.

```sh
RUSTUP_TOOLCHAIN=ohm bash scripts/perf-translators.sh
```

Each translator receives the same Wasm file. Independent temporary Cargo
projects compile the output with the same release toolchain and mold.
The external runner calls the reference translator's typed functions by
Wasm export name. Each named wrapper forwards once per benchmark invocation
to the same numbered function. Its call overhead depends on release
optimization. Igata uses `Instance::invoke` with its ordinary fuel,
cancellation and trap machinery. Both use checked memory.
No external translator code ships in Igata or its generated guests.

The script runs both executables three times, reversing the order for
the middle pair. The fixture verifies all 104 invocations against Rust,
including final page contents in the memory tests. The script requires one
well-formed timing line for each kernel in fixture order and checks the
result checksums across translators.

Python 3.9 or newer with Unix `wait4` measures one offline, single-job
release build per translator in a fresh Cargo target directory. After a
suite passes all checksum comparisons, its JSON line identifies the input
by byte count and SHA-256. Generated Rust bytes exclude the shared driver.
Elapsed build time, peak RSS in KiB and executable size include the driver.
RSS is the reported high-water mark, not a sum across processes. Igata
builds first and filesystem caches remain warm between builds.

The early wasm2rs measurements below used direct calls
to numbered functions. All six kernel checksums in the comparison below
matched in every round. Each number is the median of the three reported
medians in nanoseconds per iteration on the shared x86-64 host.

| Loop | Igata before pre-test batching | wasm2rs in first run | Igata after batching and moves | wasm2rs in second run |
|---|---:|---:|---:|---:|
| Self-tail | 10.7077 | 0.5685 | 0.5900 | 0.5794 |
| Scan | 1.9632 | 0.5684 | 0.5919 | 0.5852 |
| Arithmetic | 2.5893 | 2.6008 | 2.7013 | 2.8049 |
| Copy | 0.1376 | 0.5621 | 0.2116 | 1.0065 |
| Fill | 0.0701 | 0.0238 | 0.1201 | 0.0400 |
| Wrapping sum | 0.1139 | 0.2866 | 0.2366 | 0.5859 |

The initial scan and self-tail gaps motivated a pass for zero-tested
countdowns. It preserves the first and final tests and prepays only complete
trips, including the cost of the skipped tests. A self-tail transfer
requires a decreasing last parameter, a zero base case and a straight-line
body with no possible traps. Calls still count toward profile totals.
In 83,392 paired checks across i32 and i64 a dynamic step forces the
ordinary path and the test compares return value or trap, fuel remainder
and profile counts. Inputs include the first numbers above 32 bits and the
maximum unsigned 64-bit counter.

In the intermediate version batching alone brought scan to 0.5814 ns
while self-tail remained at 10.4727 ns. Direct disjoint moves for up to 16
arguments exposed register reuse across iterations. Scratch slots now
clear once on leaving a pure tail batch. Declared locals still reset on
every trip. Together these changes brought the scalar fixture to 2,940
bytes of generated body code.

The memory loops were unchanged between the two tabulated runs. Variation
in both implementations shows why a small absolute difference should not
be interpreted as a stable ranking. Igata's copy and sum were faster here,
while its byte fill remained slower. An additional fixed-size branch for
full fill batches increased generated body size from 4,027 to 4,115 bytes
and measured 0.1151 ns versus 0.0362 ns externally. This did not improve
the relative gap and the branch was discarded. Increasing the batch size
would delay cancellation checks, so interruptible fills retain the 64-trip cap.


### Fill loop follow-up

A later assembly check on x86-64 found real stores in the external
translator's optimized fill function. LLVM emitted two unaligned
16-byte stores per vector iteration and a scalar tail. The Igata
baseline called `memset` for a dynamic length and repeated the range
check and block dispatch for each group of at most 64 elements. Both
drivers read back the entire page outside the timer.

Igata computes the writable prefix that fits the remaining fuel.
For interruptible instances it fills complete 64-element slices in a tight loop with a budget and
cancellation check before each slice. Any short tail returns to the
ordinary checkpoint. Repeated bytes are valid for one-, two-, four-
and eight-byte stores. A single call to fill the entire range would
defer cancellation until the end of a potentially large write.

The contiguous fixtures ran in the order baseline, revised, revised,
baseline with Ohm and mold. Each run used 101 measured invocations
of 8,000 byte stores after three warmups. All page checks passed and
every fill checksum was `bdef86d4`.

| Address type | Earlier ns/byte | Revised ns/byte | Generated fixture bytes |
|---|---:|---:|---:|
| memory32 | 0.1426 / 0.1328 | 0.0537 / 0.0426 | 4,027 → 4,714 |
| memory64 | 0.1490 / 0.1403 | 0.0726 / 0.0714 | 3,988 → 4,675 |

A separate rerun of `scripts/perf-translators.sh` measured 0.0714 ns/byte
for Igata and 0.0275 for wasm2rs (median of three medians). The external
fill remained faster on this host. Its default settings omit metering
and cooperative interruption polls.

The expanded [tests](../tests/optimizer.rs) compare 17,820 memory32
and 23,490 memory64 executions against scalar loops. These include
unaligned repeated-byte stores with displacements, buffers that end
between complete chunks, and fuel immediately below and above the
64- and 128-iteration boundaries.

### Fills without an interrupt source

A private fill of at least 128 funded, writable elements can use one
slice operation when the instance has no deadline, no worker token and
exclusive access to its cancellation flag. `Arc::get_mut` rules out
both other owners and outstanding weak references. The runtime checks
the flag again after acquiring exclusive access in case another owner
requested cancellation and dropped its token after the entry poll.
The guarded path charges exactly the completed stores and returns to
the normal checkpoint at a fuel or memory boundary.

The [runtime test](../tests/runtime.rs) checks exclusion of each interrupt
source. Another 240 [paired guest executions](../tests/optimizer.rs)
exercise both address widths, with and without each interrupt source,
comparing traps, unspent fuel and all memory bytes to the scalar loop.
These include partial writes at the end of memory and partial budgets
inside a long fill.

The same contiguous fixtures ran with fresh release binaries from
the previous and revised compiler, in that order and then reversed.
Each median covers 101 calls after three warmups, on a shared Linux
x86-64 host with Ohm 1.100.0-18 and mold 2.37.1. Each call fills
8,000 bytes with no interrupt source.

| Address type | Earlier ns/byte | Revised ns/byte | Generated fixture bytes |
|---|---:|---:|---:|
| memory32 | 0.0626 / 0.0739 | 0.0288 / 0.0326 | 4,714 → 4,798 |
| memory64 | 0.0714 / 0.0712 | 0.0301 / 0.0376 | 4,675 → 4,759 |

A separate three-round `scripts/perf-translators.sh` run recorded
0.0351 / 0.0439 / 0.0362 ns per byte for Igata and
0.0439 / 0.0375 / 0.0439 for wasm2rs 0.8.1. The observed ranges
overlap. All checksums and full-page assertions matched. This workload
does not predict throughput with a live cancellation handle or a
deadline, where the checked 64-element loop remains in use. The
[wide-fill benchmark](#multi-byte-fill-coverage) exercises that path with
a live cancellation token.

### 64-bit counters

The additional `count64` fixture in `scripts/perf-passes.sh` rotates a
64-bit accumulator after adding the counter. The tail form adds negative
one and the pre-tested scan subtracts one. Both variants run 100,000
iterations per call, with three warmups and 101 timed calls. Each produced
checksum `0x212a36d2f6b69174`. The two binaries ran in the order earlier,
extended, extended, earlier with the same generated release profiles.

| Loop | Before i64 recognition, ns/iteration | With i64 recognition, ns/iteration |
|---|---:|---:|
| Self-tail | 10.2903 / 10.0216 | 0.8092 / 0.8422 |
| Scan | 3.7895 / 3.8206 | 0.8344 / 0.8428 |

## Direct calls across generated packages

The first split-crate implementation disabled integer leaf substitution.
As a result a loop calling a five-instruction arithmetic helper returned to
the frame dispatcher on every trip. The compiler now records direct call
targets during reachability analysis. For balanced and speed builds it
places up to 256 distinct eligible helpers in the existing support package.
This avoids a cycle between caller and callee packages. Identical bodies
share a helper and hot entries have priority. The original function entry
stays in its assigned package for exports and indirect calls. Instrumented
builds, size and fast-build profiles, vector modules and continuation
modules retain normal calls.

```sh
RUSTUP_TOOLCHAIN=ohm IGATA_SPLIT_CRATES=4 bash scripts/perf.sh balanced
```

These measurements used 101 samples of 50,000 iterations after three
warmups. All outputs were checked by the same Rust driver. The order
was earlier, optimized, optimized, earlier, each with a fresh release
build using one job, Ohm and mold. Each cell reports two medians in
nanoseconds per iteration.

| Loop | Split, earlier | Split, shared helpers | Native Rust during shared-helper runs |
|---|---:|---:|---:|
| Calls | 31.7873 / 31.0899 | 0.5841 / 0.5741 | 0.5662 / 0.5727 |
| Mix | 1.3833 / 1.3963 | 1.4460 / 1.4762 | 1.4398 / 1.4594 |
| Ring | 2.4807 / 2.3616 | 3.4969 / 2.4926 | 2.5104 / 2.3159 |

Only Calls uses the new helper. Its result reflects both inlining and
the now eligible countdown batch. The two other loops show the variation
on this shared host. Generated Rust grew from 147,903 to 148,530 bytes,
and executables from 648,696 to 649,008 bytes. Fresh builds took
9.203 / 8.294 seconds before and 10.302 / 10.185 seconds after.
The [sharding suite](../tests/sharding.rs) checks cross-package aliases,
a hot target beyond the helper budget, disabled profiles, frame depth
and fragmented callers. [Counted-loop checks](../tests/loops.rs) run
against single-package and four-package builds, comparing traps,
remaining fuel and results under the same budgets.

### Accounting after an inlined call

An inline call used to combine the caller's prefix and suffix into one
charge. A low budget could then prevent a memory write before the call
that ordinary dispatch would have completed. Generated code now charges
the suffix separately. Pure countdowns retain batching by reproducing
the first iteration's call, frame and suffix checks in order before
prepaying any further complete trips. [Leaf tests](../tests/leaf.rs)
compare 12,030 outcomes per configuration with normal dispatch, single
package substitution and four-package substitution. They check visible
writes, traps, results and unspent fuel across depth and stack limits.

A further pair of four-package runs with the same 101-sample command
measured 0.5578 ns per Calls iteration before this correction and
0.6081 ns after. Native Rust measured 0.5566 and 0.5929 respectively.
These samples include host variation. The additional check increased
generated Rust from 148,976 to 148,988 bytes.

### Multiple memories

[Mixed-width loop tests](../tests/optimizer.rs) compare 528 cases against
the same Wasm loop with a variable decrement of one. Each compares the
result or first trap, fuel and all three private memories. Both directions
between memory32 and memory64 use the actual address width of each operand.
A fourth shared memory is deliberately excluded from batching, even if
only the load or only the store uses it.

For a 32 KiB working set, the source of the copy was memory32 and its
destination was a secondary memory64. Sum and fill used that secondary
memory. The guest was compiled in release mode with Ohm and mold in both
cases. Each entry is the median of 101 timed calls after three warmups,
in earlier, revised, revised, earlier order on one shared x86-64 host.
The earlier compiler predates the runtime function environment changes.

| Loop | Earlier ns/byte | Revised ns/byte |
|---|---:|---:|
| Copy | 0.9842 / 0.6678 | 0.0559 / 0.0779 |
| Wrapping sum | 0.5957 / 0.6217 | 0.0269 / 0.0403 |
| Fill | 2.5698 / 3.0246 | 0.0232 / 0.0284 |

The harness consumed the return value and exposed the whole destination
buffer to a black box outside the timer. The destination checksums agreed
in both pairs. The exact timing depends on scheduling and cache state.

A follow-up tried removing the 64-iteration cap for private copy and sum
loops when no interruption was possible. It bounded the funded prefix by
both memory lengths and the forward overlap distance. All five targeted
optimizer tests passed. In five further ABBA rounds (ten medians per
variant), copy moved from 0.0844 to 0.0746 ns/byte and sum from 0.0427 to
0.0462. The unchanged fill control also moved from 0.0306 to 0.0282.
The ranges overlapped. The extra branches were removed because the
measurement did not establish a consistent improvement. The separate
fill optimization still uses the full private prefix.

### Rotate and combine recurrences

For a guarded countdown with a single accumulator, rotation distributes
over AND, OR and XOR. Combining four iterations in a balanced tree shortens
the dependency chain. The scalar suffix retains the final iteration and
its local state. The rewrite stays within a funded polling interval.
Differential tests cover 34,560 combinations of function, seed, counter and
fuel, including profile counters and traps.

Five ABBA rounds on the passes fixture (100,000 iterations, three warmups,
101 samples per process) produced these medians of ten medians, in ns per
iteration. Each candidate had its own baseline.

| Candidate | Tail before / after | Scan before / after |
| --- | --- | --- |
| Poll cap 4096 on uninterrupted runs | 0.5896 / 0.5869 | 0.5905 / 0.5862 |
| Four iterations | 0.6331 / 0.3801 | 0.6067 / 0.3775 |
| Eight iterations | 0.6305 / 0.4171 | 0.6165 / 0.4394 |

Keep four and retain the original polling cap. A fresh run of
`scripts/perf-translators.sh` against wasm2rs 0.8.1 matched all 18 checksum
pairs. Medians of three runs on this host follow. Arithmetic is close
enough to treat as a tie. These are kernel results, not whole-application
speedups.

| Kernel | igata | wasm2rs |
| --- | ---: | ---: |
| Tail | 0.2933 | 0.6046 |
| Scan | 0.3643 | 0.5966 |
| Arithmetic | 2.9359 | 2.9444 |
| Copy | 0.1815 | 1.0052 |
| Fill | 0.0250 | 0.0437 |
| Sum | 0.1790 | 0.5884 |

### Integer identities in generated Rust

The expression builder now eliminates identities, constant results and
same-slot comparisons inside a single total expression. It preserves the
low-word conversion when the caller supplied high bits to an i32 argument.
Potentially trapping instructions have already executed before the builder
can discard their results. The [optimizer test](../tests/optimizer.rs)
compares 400 forms against the scalar runtime, with ten inputs each, plus
a division trap and a chain of masked shifts and arithmetic.

A synthetic input with 1,500 exported i32 functions starts each with
`local.get 0 i32.const N i32.add` for distinct N from 0 through 1499.
Each then repeats add zero, AND minus one, multiply by one and arithmetic
shift by 32 ten times. The sum of generated part file lengths fell from
3,248,670 to 1,073,644 bytes. Seven debug translator runs per binary
gave medians of 1,033 and 683 ms respectively. A separate baseline was
709 ms and the ranges overlapped. The size reduction is reproducible.
The timings do not establish a general translation speedup.

### Uninterrupted countdowns and contiguous spans

The uninterruptible fill guard also works for pure countdowns, checked
copies and reductions. For copies, bound the run by remaining source and
destination bytes. When the destination follows the source in the same
memory, cap the run at the distance between the two pointers. Repeating
that copy sees prior writes in the same order as a scalar forward loop.
An incomplete element always goes through the ordinary trap path.

Two runs of [the comparison script](../scripts/perf-translators.sh) on
the same x86-64 machine used Ohm, mold and release guests. The entries
are medians of three process medians in ns per Wasm iteration. Checksums
matched in every process. The last column uses wasm2rs 0.8.1 as a separate
executable during the second run.

| Kernel | Earlier Igata | Extended guard | wasm2rs |
|---|---:|---:|---:|
| Tail recursion | 0.3884 | 0.2894 | 0.5725 |
| Pretested scan | 0.3886 | 0.2957 | 0.5724 |
| Arithmetic | 2.8752 | 2.6148 | 2.6212 |
| Copy | 0.2091 | 0.1201 | 1.0541 |
| Fill | 0.0387 | 0.0413 | 0.0376 |
| Sum | 0.1727 | 0.0951 | 0.5634 |

Tail recursion, pretested scan and fill were unchanged controls. Their
variation illustrates the effect of other work on this host. In a
separate alternating trial of the arithmetic loop with nine processes per
version, medians were 2.8878 and 2.8379. The arithmetic difference is
small relative to run-to-run variation. The isolated copy and sum trial
showed larger changes, from 0.2166 to 0.1176 and 0.2215 to 0.0951.

## Instabox translator comparison

[Run 52722788191](https://github.com/mkusaka/igata/actions/runs/52722788191)
built the audited wasm2rs 0.8.1 archive after verifying its SHA-256.
The [comparison script](../scripts/perf-translators.sh) uses the same WAT
input and Rust release harness on one runner. The compiler and generated
guests have no dependency on the comparison tool. Each number is the
median of three round medians in nanoseconds per iteration. Round two
reversed execution order. All 18 pairs of checksums matched.

| Kernel | Igata | wasm2rs 0.8.1 |
| --- | ---: | ---: |
| Self tail recursion | 0.1965 | 0.4552 |
| Pre-tested scan | 0.1948 | 0.4543 |
| Arithmetic | 2.0409 | 2.0445 |
| Copy | 0.0464 | 0.4557 |
| Byte fill | 0.0112 | 0.0138 |
| Integer sum | 0.0626 | 0.2291 |

Arithmetic timings overlap across rounds. The very small per-element
costs of contiguous operations reflect batching on cache-resident data.
The results do not predict end-to-end latency for an arbitrary module.

### Multi-byte fill coverage

The subsequent wide-fill change extends the guarded path to invariant
two-, four- and eight-byte operands, including negative zero and NaN bits.
Repeated bytes retain slice fill. Other values use exact-width chunks
with little-endian bytes. The [differential tests](../tests/optimizer.rs)
exercise memory32 and memory64, offsets, partial writes, interrupts and
remaining fuel against equal-cost scalar code. [The first run](https://github.com/mkusaka/igata/actions/runs/52723395258)
passed all twelve optimizer tests. The byte-fill row above predates this
change and does not measure the new path. Run the paired release benchmark with
`cargo test --locked --test wide_fill wide_fill_cost -- --ignored --nocapture`.
It compares repeated-byte and patterned constants at widths of two,
four and eight bytes with an equal-cost scalar loop in the same generated
crate. It alternates execution order and reports the median of 101 measured
calls per variant in nanoseconds per element after three warm-ups. Every
call checks the final pointer and all memory bytes, and each pair checks
remaining fuel. Validation and memory initialization are outside the
measurements. The benchmark repeats the comparison with a cloned but unset
cancellation token. This keeps the 64-element polling path active without
interrupting the guest. The 4,000-element count covers complete polling
chunks and a final partial chunk.

For the comparison with memory64 addresses and i64 trip counters, run
`cargo test --locked --test wide_fill wide_counter_fill_cost -- --ignored --nocapture`.
The i64 loop tests its post-decrement counter with `i64.eqz; i32.eqz`.
Both variants execute the same number of Wasm instructions, and the scalar
variant takes its decrement from a parameter.

## GitHub-hosted Ubuntu comparison with named exports

[Run 52805293772](https://github.com/mkusaka/igata/actions/runs/52805293772)
used Ubuntu 24.04, rustc 1.100.1 and WABT 1.0.34 at `09394e93`.
All 18 checksum pairs matched. Each entry is the median of three round
medians in ns per iteration, with the execution order reversed in round two.

| Kernel | Igata | wasm2rs 0.8.1 |
| --- | ---: | ---: |
| Self tail recursion | 0.2023 | 0.4657 |
| Pre-tested scan | 0.1993 | 0.4628 |
| Arithmetic | 2.0981 | 2.0864 |
| Copy | 0.0464 | 0.4420 |
| Byte fill | 0.0112 | 0.0138 |
| Integer sum | 0.0614 | 0.2266 |

The arithmetic ranges overlapped (2.0539–2.1027 and 2.0032–2.0894).
This run predates the JSON build measurements. The runner also differs
from the earlier series, so these timings cannot isolate wrapper overhead.
