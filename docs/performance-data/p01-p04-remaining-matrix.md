# Runtime benchmark remaining matrix (P01–P04)

Read-only re-audit of existing completed measurement steps, not new
benchmark execution or latest-main acceptance. P05–P07 generation targets
remain separate. No production source adoption.

## Historical scoped actual measurements

At de59d5ee5af6c75056a27df5d89c04108d8448bb05eab981881d34a758d5ad58
(tree1a772de48420051040abf602b0f862f4fdd5d9e38e7ce8e417c6273ef94d831c),
[differential run52966513425/job163991809195](https://github.com/mkusaka/igata/actions/runs/52966513425)
completed five-profile stateful Wasmtime trace (seed6778; 4316 cases,
334 callbacks and exact traps), engine comparison, fresh/warm instance
initialization, snapshot and artifact upload. **Overall workflow failed**
only afterward in the separate LLVM pass step ("LLVM pass timing report
missing or empty"). Preserve the successful measured steps and unrelated
failure distinctly. Previous
[fc687e6d run52848308752/job163599290647](https://github.com/mkusaka/igata/actions/runs/52848308752)
has the same step distinction. Exact public job-log compact receipts:
[p01-p04-existing-job-log-receipts.json](p01-p04-existing-job-log-receipts.json)
SHA86671c994995489bc3d8b418c8b401cc049ec2d7bdfcaad00fe14d1f0d251b92;
[historical harness pins](p01-p04-historical-harness-pins.json)
SHAe78d9fb40b9c8ddac453557a5c23f0395ae63fb43e48561975e1074dbe30870b.
All 16 source/fixture/Cargo Git blob pins matched the reviewed files.
Raw artifacts were not opened.

**P01/P02.** Actual balanced three-kernel measurement on one runner:
Ubuntu24.04 x86_64, Rust1.100.1, GCC13.3.0 C11 -O3, V8
12.4.254.21-node.57, Wasmtime51.0.0 via Python, 101 samples of
50,000 iterations plus three warmups. Same 259-byte assembled Wasm SHA
0105bd71653cbbd8c057087f6beca37e05ce1cf0a0e47db07aa972e0f3a31cae.
Generator output SHA87aa24dd8b6e4112c9b0bb1390545986293dee42c55a3d6e98691c3ca1a1dbc6.
Existing harness ratios use unrounded elapsed p50 medians.

| Kernel | Igata p50/p95/p99 ns/iteration | C p50 | Wasmtime p50 | Igata/C p50 | Igata/Wasmtime p50 |
|---|---:|---:|---:|---:|---:|
| Mix | 1.2827 / 1.4760 / 1.5455 | 1.2820 | 1.7095 | 1.001 | 0.750 |
| Ring | 2.3151 / 2.5438 / 2.5866 | 2.0509 | 2.7463 | 1.129 | 0.843 |
| Calls | 0.5138 / 0.5533 / 0.6717 | 0.5131 | 1.1294 | 1.001 | 0.455 |

Selected p50 values 3/3 meet P01 initial<=3x/long<=1.5x and P02
initial<=1.5x/long<=1x in this run. Earlier separate fc687 head gives
C1.001/1.129/1.002 and Wasmtime0.742/0.836/0.449 (mix/ring/calls).
Older historical local calls observations and different profiles/hosts
cannot establish controlled improvement. **Selected medians observed,
representative acceptance on current main open.** P50 ratios compare
separate medians, not matched per-sample ratios. Engines execute
successively; Wasmtime includes one Python binding call per sample,
default engine/metering differs. Existing Rust/native guest oracle
checks every warmup/return, every final ring word and exact fuel
4+N*13/23/15 (650004/1150004/750004). External C/V8/Wasmtime verify
all returns and sample/order, not full external ring bytes (memory
not exported in the comparison WAT).

**P03.** Fresh and warm Instance::new 101 samples each, warm three
discarded warmups. Construction includes Limits and guest initialization,
drop/launch/loading outside the inner timer. Cold filesystem cache not
asserted. Whole process first launch is separate one wall-time sample.

| Measurement | Fresh-instance p50/p95/p99 µs | Warm-instance p50/p95/p99 µs | First process wall ms |
|---|---:|---:|---:|
| de59 | 19.043 / 23.688 / 24.987 | 1.171 / 1.180 / 1.187 | 0.635 |
| fc687 | 19.404 / 23.651 / 29.163 | 1.168 / 1.198 / 1.397 | 0.666 |
| Prior local 12-30 | 27.067 / 39.512 / 56.597 | 1.651 / 1.768 / 1.933 | 1.975 |

Selected inner construction distributions below both initial1ms and
long100µs; whole Hosted process wall meets initial but misses long
(0.635ms/0.666ms). Older single local process wall exceeds initial. Do
not quietly substitute construction for launch if required, or call
single wall samples full distributions. Small-instance matched workload
cohort open, not checkpoint clone or separate engine embedding test.

**P04.** Same de59
[translator run52966513243/job163991808922](https://github.com/mkusaka/igata/actions/runs/52966513243)
actual 100k-trip arithmetic batch/scalar comparator, 101 paired
samples after three warmups. Batch exclusive/polling2.0311/2.0761
ns/iteration, scalar2.0390/2.0375. Actual paired polling overhead p50
batch2.250%, scalar0.000%, checksum0xefbae5fa, all exact finite-budget
return/trap and remainder checks. Both modes meter fuel; cloned
cancellation token changes poll and batch behavior. This is **not** a
metering-on/off comparator. True isolated fuel overhead unknown;
initial<=20%/long<=5% both unverified. Previous c1e0 translator run
52807617022 reported absolute mode medians only, not paired overhead.

## Remaining acceptance (plan only, no trigger)

One separately permitted quiet standard runner; exact current-main
compiler commit/tree/lock/build executable hashes, pinned harness/fixtures,
regular locked release flags, Rust/Cargo/mold/GCC/Node/V8/Wasmtime
versions and engine config. Wasmtime51.0.0 locked wheel SHA
cb4a48bae3de3c0ca99a67e05debbe4bfe48bea7f25ac71ee42fb3fd681ef93c.
Re-pin actual generated code, toolchain and input bytes; historical
harness identity is not current compiler identity. Independently
repeat paired balanced seed windows, stable order and A/A noise controls,
report every raw trial/absolute time/unrounded ratio/p50/p95/p99 and
threshold outcomes; no sample exclusion or hidden resource fallback.

| ID | Required new same-runner evidence (when specifically permitted) | Negative/oracle gate |
|---|---|---|
| P01 | Exact native C vs generated runtime same positive trip counts/seeds/algorithm. Include current mix/ring/calls and more representative scalar/tail/pretest/memory copy/fill/sum, and real native-reference workloads only where version/ABI/input equivalence is established. Adjacent paired engine blocks or balanced repeated order. | Same independent returns and full final memory/observable state; extend ring fixture to explicit export/readback and C canonical full memory check outside timing, pin new fixture SHA and establish fresh baseline. Wrong checksum/state/seed/trip order/missing row/invalid ref rejects. |
| P02 | Same exact Wasm bytes and initialized host/import state with Wasmtime, report default versus any separately controlled equivalent metering/poll policy; preserve binding cost and named export. No wasm2rs substitute. | All warmup+timed results/state/traps match independent reference; mismatched input/engine config/unsupported ABI explicitly unmeasured. Zero denominator unavailable; noise not cherry-pick. |
| P03 | 101 fresh process and 101 warm instances, fixed minimal core/one-page+deterministic start/global/data fixtures, prespecified start/ready timer; inside and whole process distributions separate, no assertion cache cold without evidence. | Check expected successful initial memory/globals/start/callback state outside timer, wrong state/trap/missing sample rejected. |
| P04 | Separate actual accounting overhead from polling mode. Only independently approved **trusted finite benchmark-only** reference with identical work and checkpoint/poll/other safety behavior may isolate accounting. No production fuel-disable flag, no weakening controls or untrusted unmetered execution. Record same-op raw pairs, p50 of 100*(metered-reference)/reference, distribution and boundary behavior. | Exact operation count, result, checkpoint schedule and production finite fuel/trap/remainder/deadline/cancel controls; wrong expected debit or poll/state/return rejected. If isolation cannot be established, P04 remains unknown. |

No new runtime/workflow execution or adoption is reported. Earlier
workflow/LLVM failure is preserved. Remaining measurements require separate
approval. P05–07 and experimental typed-helper remaining proofs are
separate; no production integration implied by these results.
