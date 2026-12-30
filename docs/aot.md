# Ahead-of-time comparison with WABT wasm2c

The optional comparison extends [the performance matrix](performance.md).
The compiler and generated guest do not depend on WABT. This harness
requires Python 3, a C compiler, mold on GNU/Linux, and WABT 1.0.36 with
`wat2wasm`, `wasm2c`, and its matching C runtime sources. The packaged
WABT build used here puts the runtime in `src/wasm2c` under its installation
prefix. Set `WASM2C_RUNTIME` to the directory containing `wasm-rt.h`,
`wasm-rt-impl.c`, `wasm-rt-mem-impl.c` and associated includes if needed.

```sh
RUSTUP_TOOLCHAIN=ohm IGATA_WASM2C=1 bash scripts/perf.sh balanced
```

For each selected profile, the harness exports the guest memory and uses
one Wasm binary as input to both translators. WABT assembles the input,
or Wasmtime does when `IGATA_COMPARE=1` is also enabled. The generated C
and the WABT runtime compile together with GCC-compatible `-O3`, explicit
memory bounds checks and stack depth checks. The generated Rust uses the
selected release profile with high fuel and ordinary runtime checkpoints.

The three kernels, inputs, sample counts and warmups are identical. Every
returned value, including the three warmups, must agree with native Rust.
After the last invocation all 16 KiB of ring state must match byte for
byte. A mismatch aborts the run. The report includes the SHA-256 of the
input module and final ring bytes. Each invocation uses one host call.
A timing series describes the generated loop, excluding instantiation
and compilation. The harness measures generation and fresh build cost
separately, including compilation of the drivers and guest runtime.

## Linux x86-64 experiment

The following two balanced runs used Ohm 1.100.0-18, mold, WABT 1.0.36
and GCC 14.2.0. The Igata translator was prebuilt in debug mode with
`cargo +ohm build --locked` and selected with `IGATA_BIN=target/debug/igata`.
Both translated programs used optimized builds. Each result shows the
two medians in nanoseconds per iteration, with 101 samples of 50,000
iterations per run.

| Kernel | Native Rust | Igata | wasm2c |
|---|---:|---:|---:|
| Mix | 1.474 / 1.462 | 2.220 / 2.257 | 1.915 / 1.421 |
| Ring | 2.758 / 2.945 | 3.708 / 3.758 | 2.315 / 2.440 |
| Calls | 0.591 / 0.583 | 6.114 / 6.225 | 0.569 / 0.585 |

| Metric | Igata | wasm2c |
|---|---:|---:|
| Generated source bytes | 114,440 | 29,986 |
| Translator elapsed ms | 13.37 / 13.35 | 9.41 / 9.72 |
| Translator peak KiB | 12,928 / 12,928 | 13,056 / 13,056 |
| Fresh build seconds | 9.26 / 6.98 | 0.88 / 0.35 |
| Build peak KiB | 243,936 / 245,600 | 20,096 / 20,352 |
| Executable bytes | 535,728 | 20,168 |

The two 185-byte inputs matched. The final ring digest in each run was
`3a7b19f723d79475da5f78baf1f0db926d22a3d50ef14c31ea1b1f38e83bcc57`.
Generated Rust totals include embedded support sources. The C total counts
the emitted C and header only. The C build consumes additional externally
installed runtime sources. The Rust harness includes a native correctness
reference, so executable sizes are whole-program costs. The shared
development machine had concurrent builds. In particular, the translator
build modes, runtime checks, source accounting, binary runtimes and tail
latency differ. Neither series represents a controlled isolated benchmark.

### Private memory specialization

Introducing shared memories initially added a run-time sharing branch to
every load and store. Two control runs bracketing the measurements above
gave 11.156 and 9.834 ns per ring iteration, with native Rust at 2.842 and
2.698 ns. The translator now reads the declaration once and emits direct
checked slice access for a private memory. Shared accesses retain their
lock. The two specialized ring medians are lower. The calls kernel remains
substantially slower than wasm2c and merits separate investigation.

### Leaf calls

The numbers above predate the direct leaf fast path. The same three
kernels were rerun after eliminating transient depth writes for call-free
integer leaves, emitting a straight-line leaf helper, and coalescing
cancellation and deadline polling with the enclosing basic block. The
existing stack, depth and fuel bounds still apply. The regression in
`tests/leaf.rs` exercises every fuel value around a call, including the
case where only the final End instruction would exhaust the budget,
and checks duplicated callees and multiple results.

| Calls kernel | Median ns per iteration |
|---|---:|
| Initial inline wrapper | 6.114 / 6.225 |
| Avoid transient depth writes | 5.204 |
| Straight-line helper | 3.965 |
| Use the enclosing block's cancellation poll | 3.029 / 2.787 |
| Corresponding final wasm2c runs | 0.587 / 0.573 |

The final mix medians were 2.346 and 2.152 ns, and ring medians were
3.695 and 3.472 ns. All return values and the 16 KiB memory image still
matched. These observations cover this synthetic workload only.

### Counted loops

A single straight-line Wasm block ending in a decrement of an i32 local
and a conditional backedge can run several iterations between budget
polls. The translator verifies that the body never writes the countdown
local. Other local writes, total integer operations, and eligible direct
leaf calls are allowed. The first iteration pays the original block and
leaf charges, including frame checks in call order. Only complete further
iterations that fit in the remaining fuel are prepaid. An interruptible batch spans at
most 64 iterations and limits the additional work to fit a 1,024-opcode
budget including leaf costs. A single larger iteration runs alone.
Cancellation and deadline checks still occur at each batch boundary.
With no deadline, external cancellation owner, weak observer or worker
token, long straight-line loops can prepay all complete iterations. A
shared or weak cancellation handle always retains bounded polling.

The ignored `integer_kernel` test compares the same 100,000-iteration
arithmetic countdown with an exact-fuel scalar control. It alternates the two
cancellation modes and both implementations by seed and verifies the returned
value and exact remaining fuel in every invocation. After three warm-ups it
reports 101 paired samples. For each implementation, paired polling overhead
is the p50 of `100 × (polling elapsed − exclusive elapsed) / exclusive elapsed`
per seed. A zero exclusive duration makes the statistic unavailable.

Both modes account for fuel. The observable difference includes bounded
batches where polling is required, so this result measures the polling-mode
cost of this kernel. There is no unmetered baseline or acceptance threshold
in this test. Absolute timings remain in nanoseconds per iteration.

The paired runs below used the same balanced command and parameters.
The run order was baseline, optimized, optimized, baseline. Each cell is
a pair of median nanoseconds per iteration. Both baselines include
straight-line leaf substitution.

| Kernel | Baseline | Counted loops | Native Rust during optimized runs | wasm2c during optimized runs |
|---|---:|---:|---:|---:|
| Mix | 2.141 / 2.304 | 1.518 / 1.447 | 1.463 / 1.422 | 1.460 / 1.421 |
| Calls | 2.781 / 2.918 | 0.621 / 0.585 | 0.606 / 0.580 | 0.588 / 0.577 |
| Ring | 3.334 / 2.510 | 3.677 / 2.840 | 3.035 / 2.452 | 2.599 / 2.332 |

The ring loop was ineligible because of its memory operations. Its
variation illustrates the host contention in this experiment.
All four runs verified results and memory. The generated guest test
in `tests/loops.rs` compares both countdown encodings with equivalent
loops that receive the decrement as an argument, forcing one ordinary
checkpoint per iteration. Across 38,448 comparisons it checks the
return or trap and unspent fuel, including zero and negative initial counters,
partially funded calls and batch boundaries. Separate cases exercise
depth, stack limits, deadlines, a counter overwritten inside the loop
and a division trap. A float select checks exact preservation of negative zero and NaN payload bits. Floating-point arithmetic keeps ordinary checkpoints.

A separate prototype wrapped the generated ring body in a counted loop
while debiting each trip individually to preserve the exact fuel at a
possible memory trap. It measured 2.980 and 3.195 ns per iteration, both
inside the observed range without that change. The evidence did not
justify the extra code path. Memory operations retain ordinary checks.
