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
