# Repeated paired generation baseline, 2026-12-31 UTC

- Main revision: `b35701a0d02afd86d2b7deff472b821049e27b3adb5b5fdab64a7cceb08cb5a2`
- Source tree: `c00a04f297033a3a22124e90ff6176486b50b4b4b0509ca77d5c02e1c5c55740`
- Cargo.lock SHA-256: `43b2860804ca3b0273ff1d2bce1214744e194b2d0cb4e7a5d15dd6795c979737`
- Release compiler SHA-256: `29c4a15e3e859e97bb3759c79521a2731047438281e2670a9c423bbd89d7dcc1`
- Linux x86-64, kernel 6.18.64; nine available logical workers; default compiler worker selection; workspace-filesystem temporary outputs.
- Rust 1.101.0, Cargo 1.101.0, mold 3.1.0; normal release profile, thin LTO and one codegen unit.
- All five pinned Wasm lengths and SHA-256 digests are in the raw rows. The release compiler was built separately; input fetching and generated Cargo builds were not timed. This is a generation-only baseline, not an execution benchmark.

Each file is the unmodified ten-row stdout from one invocation of the paired workload with the stated order; all five files passed the generation report checker. Commands use a prebuilt release `IGATA_BIN` and the pinned `IGATA_WORKLOAD_DIR`.

| Round | Order | SHA-256 |
|---:|---|---|
| 1 | filtered-first | `284f464ff0bac5a25fafce9026b710028749509be282d4830f76dc5925fd8983` |
| 2 | full-first | `07f2f6811cde84f5c65d484a45e4681283da6d221a74e1066d9244b3273ab70a` |
| 3 | filtered-first | `02698c43cc90bd028404f8c38690585ade46faeebafb33b579798abe83174db9` |
| 4 | full-first | `deda43ca1f85e64168086de0253686e0f2b58c328562b0ea625d99bf1700eb31` |
| 5 | filtered-first | `96bd059e657e9a4c4eea7576731ece1134d877de7c800fa80403b4732f68123e` |

See [the performance results](../../performance.md#local-repeated-paired-generation-baseline-on-2026-12-31-utc) for medians and ranges.

## Lua worker-count diagnostic

Using the same compiler and pinned Lua input, `lua-worker-probe.py` measures
full-module generation with explicit candidate worker counts against the
default. Each candidate uses five pairs, alternating invocation order. The
Linux `generation-time.c` launcher reports elapsed and peak RSS; every output
tree is hashed outside the timer. For example, run the script with
`--compiler` pointing to the release compiler, `--wasm` to the pinned Lua
input, and `--timer-source scripts/workloads/generation-time.c`. Run
`--sample-phase` separately for a diagnostic Linux `/proc` sampler; those
rows are not formal timings. Both raw pair files and phase observations are
retained.

| File | SHA-256 |
|---|---|
| `lua-worker-pairs.jsonl` | `046cea67ba505e46029ee3ae5d5589b1fbffe692802013ba3107c53dc48f8b60` |
| `lua-worker-extra-pairs.jsonl` | `aa5c0748416936ba7453550b23ef67d9354cb7354743ff2b460fb1dc6a95dde7` |
| `lua-worker-phase.jsonl` | `bacab7226fdfbca46082f2b227ee0279e74265d8d8e079d5c9a8499181bcf370` |
| `lua-worker-probe.py` | `29bbe1115b3e2e6750bb4b34340e4573e71fe2f3fff9500a75c62ecfca986951` |

## Explicit simulation of the proposed automatic worker cap

The same release compiler, five pinned full-module inputs, `lua-worker-probe.py`
and Linux wait4 launcher were reused. Each input compared the default
with its predicted explicit worker count, five alternating pairs. These
measurements simulate worker selection only; the compiler source was not
changed. Each of the 50 output trees agreed with its corresponding
workload's tree hash.

| Workload | Explicit workers | Raw report SHA-256 |
|---|---:|---|
| mpy | 8 | `06a9a3673432ec7ae2c58b00e301be1e7184018bb68a0194940245d9e0b9f1cb` |
| qjs | 8 | `bde8996d0cb28803dc2537af416c3a957518d69e1dd7c32748ce0879bf17ee82` |
| graphviz | 9 | `e973441dfe3a34c88575e43f9eb4bf439f036ae4f79aa1efbab8635e55189771` |
| sqlite3 | 7 | `982e27d6b13fd0abc8a1b7bd71f5a6cd742160294de041cb25bb36d88249648e` |
| lua | 4 | `4a04a988acba9693e2516b2c3354b2d04826dece4685f7f5e3512544deeed428` |

## Actual experimental automatic-worker cap

The actual candidate compiler `e73cb8dd87b5f1154188300eb1b4e7c97c90874eca8e9321fecf5a121b54626a`
was separately built from unchanged baseline compiler sources except
for the experimental worker-cap patch. These measurements compare its
actual automatic choice against the original release default. Neither
the explicit simulation nor these generation measurements imply
runtime conformance, general compiler proof, or adoption of the patch.

- [metadata](adaptive-actual/metadata.json): compiler binary SHA-256s,
  input receipt, host CPU and measurement order.
- [100 raw rows](adaptive-actual/all.jsonl): five paired rounds, two
  compilers, five pinned workloads and two scopes. SHA-256
  `885f4752dea853db80603548a3a205c2415bf3a5fea6e3f8e1d6ce44a3efbb8e`.
- [16 complete output comparisons](adaptive-actual/tree-receipts.jsonl):
  ten default comparisons and Lua's explicit 1/4/9 workers in both
  scopes. SHA-256
  `7b51bc27ea4180bc0c5644504b20a7a5b9fc7c4195e42875e4d4332a61048fc3`.
- [summary distributions](adaptive-actual/summary.json): min, median,
  max, paired time and peak RSS ratios. SHA-256
  `809efa62988af1713d4efc6730c9b07f340810d46e3d3628e0807c8e0077be17`.
- [driver](adaptive-actual/driver.py): orchestrates the existing
  paired benchmark and report validator. SHA-256
  `8ae8e22ed880e5be67cb1e2653ae20e3367fcc7c4ef439acaf35d200b4ecff12`.
  It opens a fresh output directory, alternates compiler and scope
  order, checks exact fixture hashes and argument lists and does
  complete output-tree comparisons outside the measurement.

Candidate full-module medians pass the initial generation objectives on
all five fixtures, but Lua's 9.924 MB/s minimum is below 10 MB/s. Every
candidate full-module peak RSS observation is below 20×. Lua's
paired median time ratio is 1.136 and peak ratio is 0.825; the filtered
QuickJS paired median time ratio is 1.144. The tradeoff is not a general
speedup, and the long-term objectives remain open.

### Experimental candidate focused regression receipt

The selected tests below ran on the exact experimental candidate
`e73cb8dd87b5f1154188300eb1b4e7c97c90874eca8e9321fecf5a121b54626a`
with a separate target, Rust/Cargo 1.101, mold, one build job,
debug info and incremental compilation disabled. They ran after the
generation measurements; no test-build time is part of the timings.

```sh
cargo test --locked --offline -j1 --lib partition:: -- --test-threads=1
cargo test --locked --offline -j1 --test output --test runtime -- --test-threads=1
cargo test --locked --offline -j1 --test run infinite_loop_hits_fuel_limit -- --exact --test-threads=1
cargo test --locked --offline -j1 --test run zero_deadline_traps_before_guest_initialization -- --exact --test-threads=1
```

| Suite | Passed | Failed | Scope |
|---|---:|---:|---|
| Partition unit tests | 2 | 0 | New cap bounds/monotonicity and package placement |
| Output | 5 | 0 | Includes default and explicit worker first-error equality and preservation of prior output |
| Runtime | 22 | 0 | Includes budget trap boundary, memory/table and other runtime regressions |
| CLI exact tests | 2 | 0 | Actual generated and built tiny guest, FuelExhausted and DeadlineExceeded |

The first two commands completed with exit zero and raw local log
SHA-256 `2fa945632fcd870278ef4667f71b6b5963973fc6cccb71bfc3817440687f7a62`.
The two exact CLI tests completed with exit zero and raw local log
SHA-256 `e9918c793ad09977625a207a786f0493c4be6068508fcd5e844cdf5816c8889f`.
The CLI tests took 1.65 and 1.64 seconds respectively; their timings are
not a comparative performance result. The full test suite and broader
generated guest workloads were not rerun for this candidate. The
31 passing focused tests and 16 matching output trees do not substitute
for a general proof of the automatic worker policy or compiler semantics.

## Combined current-source worker experiment

This separate exact-source comparison rebases the worker-only
candidate on the fused-memory baseline remote main `913ab5a6`
(local `2f3c231a439684165d156d6a67539e9ee7d28dc1eb7cadf29bcd46432eb108af`);
isolated candidate
`f80ba68d849c7837698f7f95e5857190598b404690baeb8e62532a90fb0c3afc`.
The [metadata](adaptive-combined/metadata.json) binds both trees and
release executable SHA-256s. A shared-target attempt returned the same
binary hash and no root compilation; it was not used. Both measured
executables came from independent actual release builds.

- [All 100 paired rows](adaptive-combined/all.jsonl), SHA-256
  `9abad1f0758e8f1012f18b7c82ea613790b8a2d10b1f08a11375ee5414ff0408`.
- [16 output-tree receipts](adaptive-combined/tree-receipts.jsonl), all
  equal; SHA-256
  `acb6b20644c96fad4c03c59224822584cdbb3a4931f91c8fb56f95a58b3c6d5c`.
- [Summary distributions](adaptive-combined/summary.json), SHA-256
  `844c4f7a8daa1c45de9a60babbaf990f2dc49cbc49711952c9fa234791cf3444`.
- [Driver](adaptive-combined/driver.py), SHA-256
  `b8c7848f0eead833e53cf2fbff85a8153ecb159a4d525728cfd7f9ed83403689`.
  It checks the historical input and argument identities but compares
  generated sizes against the new paired baseline.

Every candidate full-module median satisfies the initial three
generation objectives and all 25 full-module RSS observations meet
20×. All five workloads have minimum throughput below 10 MB/s. The
paired time ratios indicate broad regressions compared to the new
baseline, not just Lua. Graphviz's worker count is unchanged yet its
timing shifts, suggesting variability in the measurements, not proof
of a particular cause. Retain all observations, and keep adoption
open rather than interpreting the earlier run alone as a speedup.
