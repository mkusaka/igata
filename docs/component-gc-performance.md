# Component GC boundary performance

The workload in [component_gc.wat](../scripts/workloads/component_gc.wat)
round-trips each argument through a core identity function. The timed call
includes guest dispatch, canonical lowering, managed allocation, and lifting.
The [driver](../scripts/workloads/component_gc.rs) collects before each call
and checks the entire result after timing. It discards five warm-ups and reports
the median of the next 31 calls for each export.

Run `bash scripts/perf-component-gc.sh` with the local ohm toolchain and mold.
Set `IGATA_BASE` to an executable built from a comparison revision with the
`components` feature. Optionally set `IGATA_BIN` for the candidate. Both
compilers consume the same fixture with `--profile speed`. The script builds
the generated guests in separate release target directories and launches four
processes in baseline, candidate, candidate, baseline order.

## Measured changes

The [paired run](https://github.com/mkusaka/igata/actions/runs/52721785989)
used an Instabox medium x86-64 Linux runner and stable Rust 1.101.0. The two
baseline processes used compiler sources from `cd3a9d73`, before replacing
per-element canonical conversions and duplicate heap buffers. The two candidate
processes used `aff21395`. Each cell gives both process medians in chronological
order, in microseconds.

| Input | Baseline (µs) | Candidate (µs) |
| --- | ---: | ---: |
| All 65,536 signed 16-bit values | 2741.139, 2810.512 | 233.620, 271.818 |
| 65,536 bytes cycling through 0–255 | 46.300, 46.750 | 28.723, 28.642 |
| UTF-8, 65,536 bytes | 72.408, 72.158 | 54.482, 54.241 |
| UTF-16, 40,960 code units | 87.791, 87.471 | 77.967, 79.629 |

Both string cases use `aé🌲x` repeated 8,192 times. Managed arrays take
ownership of already prepared storage. Numeric list lifting dispatches once on
the element type and reads a checked slice. The input with the largest change
is the signed list, which used to perform individual heap lookups and general
canonical value conversions.

Two alternatives slowed down this UTF-16 workload. A separate
[encoding pass](https://github.com/mkusaka/igata/actions/runs/52720447999)
to size the buffer took 93–95 µs against 89–92 µs for its baseline. Counting
units by [inspecting UTF-8 bytes](https://github.com/mkusaka/igata/actions/runs/52721285733)
took 108–109 µs against 86–88 µs. The selected implementation reserves at most
one UTF-16 unit per input byte, encodes once, then releases spare capacity.
This trades temporary capacity for fewer traversals.

These results characterize large, in-memory identity calls on one runner.
They exclude compilation, explicit collection, and correctness checks.
Small values, multicomponent routing, asynchronous waits, and other processors
need separate measurements.
