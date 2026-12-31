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

### Combined candidate release tests

Exact candidate `f80ba68d849c7837698f7f95e5857190598b404690baeb8e62532a90fb0c3afc`
ran these ordinary locked offline Cargo tests, against its independent,
actual fresh release build. The accepted test subset was 31 passed,
0 failed: partition 2, output 5, runtime 22, CLI exact 2 (including
actual default-generated guest build and FuelExhausted/DeadlineExceeded).

```sh
cargo test --locked --offline --release -j1 --lib partition:: -- --test-threads=1
cargo test --locked --offline --release -j1 --test output --test runtime -- --test-threads=1
cargo test --locked --offline --release -j1 --test run infinite_loop_hits_fuel_limit -- --exact --test-threads=1
cargo test --locked --offline --release -j1 --test run zero_deadline_traps_before_guest_initialization -- --exact --test-threads=1
```

All commands exited zero; raw local log SHA-256
`87943fc75fdfe712e6e1f0b9907a4fafac92367ac4ba1b6a912bdc848ef55965`.
The actual executable hash remained
`60a845b9bf849507fdf753039f6819380128def290b24da90da8fa176647844b`.
The full test suite and general compiler proof remain separate.

## Adjacent randomized AA and AB control

The A/A arm uses the same exact baseline binary for both labels; A/B
uses the same baseline and exact combined candidate as above. This
independent timing diagnostic retains every sample. The schedule uses
seed 20261231 and balanced arm order, one non-timed warmup per input,
scope and binary, followed by 320 timed rows in 160 adjacent pairs.
All 32 strict ten-row validators passed. No sample is excluded.

- [Metadata](adaptive-control/metadata.json), [schedule](adaptive-control/schedule.json),
  [warmups](adaptive-control/warmup.jsonl), [completion](adaptive-control/completion.json),
  and [validator result](adaptive-control/validator.txt).
- Raw rows, 40 per round, chronological order:
  [1](adaptive-control/round-1.jsonl), [2](adaptive-control/round-2.jsonl),
  [3](adaptive-control/round-3.jsonl), [4](adaptive-control/round-4.jsonl),
  [5](adaptive-control/round-5.jsonl), [6](adaptive-control/round-6.jsonl),
  [7](adaptive-control/round-7.jsonl), [8](adaptive-control/round-8.jsonl).
  Concatenation SHA-256
  `f81a4250d1afc24a709c00e69e99377eb4e95323a90e13ccf15fc9a778035fb2`.
- [160 paired ratios](adaptive-control/pairs.jsonl), SHA-256
  `b668fa9dc2fbd9f9906bbbd1f49f6b35d880cdf4e1c3c3d720b5b37354513acc`.
- [Summary distributions and individual paired samples](adaptive-control/summary.json),
  SHA-256
  `c593c3be0c41ba273f5e9592617a02618bea9dab15b0b6cdc93f4db24c306e82b`.
- [Driver](adaptive-control/driver.py), SHA-256
  `562f4808b572157894bb095b1f670285dcf40351a33020eb7180a4a42442a1c1`.

52 of 80 A/A time pairs are outside ±5%, despite identical executable
bytes; controls expose timing variability. The candidate is not adopted:
the Lua median RSS ratio to Wasm is 20.530 (only 1/8 within 20×),
and paired median time ratio 1.229 (all eight are 1.126–1.372).
MicroPython and SQLite full-module paired median times also exceed
1.05. These results are retained together with the earlier two
candidate experiments.

### Static batch model

[Model script](adaptive-control/batch-model.py) SHA-256
`7f4afc0eb95ff3c654ca9faa2eb14329fe1fb1354115126e18812892a3a97cfb`;
[predicted schedules](adaptive-control/batch-model.json) SHA-256
`f9da5d278ac1b1c8b2882444d413e2a43364c0ba36d853323f9048b538401a62`.
This reads pinned Wasm code-body lengths and models the existing batch
sizing formula; it is not measurement of process allocation, worker
thread lifetime or time. The hypothetical five-worker,
128-body Lua row is a follow-up design point, not an implemented policy.

## Independent live-batch B1

Baseline main `317c3249231c524f42c21faf7ae8868b1892995ddf9efeeca56d10f81c9413af`
(local `e1beb99500c5e38a41998d540fe7c48b2c16fcb5913eb882bbbd6d56f7c82630`).
Candidate source patch `e6875067ca3c881529501dbc5314066123fa7028ff23ec161982248cf7b5aec7`,
actual same-path eval `9a912b8356d77b23dd768962c0675b50cf69e19fc9bedf4947c4566d074e9476`
with identical candidate tree. Real Cargo root recompilations,
not an unproven Fresh result, are documented in the
[baseline build receipt](batch-b1/baseline-build.json) (SHA-256
`42cdceb6309fe1d78edc0d0e0d3b65af49a1c3a667f85305f68d92e614d29306`)
and [candidate build receipt](batch-b1/candidate-build.json) (SHA-256
`f4e92d017491252ba2d294ea910748ba415ca5ef819337e9408f6e8576eef55c`).
The prior measured baseline's independent executable and source
commit were retained.

- [Metadata](batch-b1/metadata.json), [schedule](batch-b1/schedule.json),
  [warmups](batch-b1/warmup.jsonl), [completion](batch-b1/completion.json),
  and [validator result](batch-b1/validator.txt).
- Raw 320 rows in eight chronological forty-row files:
  [1](batch-b1/round-1.jsonl), [2](batch-b1/round-2.jsonl),
  [3](batch-b1/round-3.jsonl), [4](batch-b1/round-4.jsonl),
  [5](batch-b1/round-5.jsonl), [6](batch-b1/round-6.jsonl),
  [7](batch-b1/round-7.jsonl), [8](batch-b1/round-8.jsonl).
  Concatenation SHA-256
  `fcb147a0834794495aac8af9e3094f6e0a03b2ea04e10253ae34aaec26757fd1`.
- [All 160 paired ratios](batch-b1/pairs.jsonl), SHA-256
  `6525dcce4117bf73a54716b87b993719ac40cb23927b7a606d20ad858cc10ae1`.
- [16 equal complete output trees](batch-b1/tree-receipts.jsonl),
  SHA-256
  `1bb4a15ca5597db8b7d678cba0511804f79d343b4bd35bc524049050e5c631f7`.
- [Summary distributions](batch-b1/summary.json), SHA-256
  `1f0dcfd829947564366fbd8417d50f1bb8ab5fb79d60365036e559a80d88fd75`.
- [Driver](batch-b1/driver.py), SHA-256
  `0d1d517e688640c9a5b992e0f80de93c635f73da02c0231765bc0681ddf1dd96`.

The B1 experiment preserves worker concurrency and changes live
batch caps within the small automatic size window only. It is not
accepted: Lua's median RSS/Wasm is 20.192, only 2/8 observations
within 20×; paired time medians 1.150 full and 1.230 filtered.
57/80 identical binary A/A pair ratios fall outside ±5%.
The result does not establish causality or a general optimal
threshold; all observations remain part of the evidence.

### B1 selected release tests

On exact eval `9a912b8356d77b23dd768962c0675b50cf69e19fc9bedf4947c4566d074e9476`
(tree `cbbe7a1aa799737005d11c85db6996f54c075c3970625cc59f08c22fa2ee02ee`),
ordinary locked offline release Cargo completed the selected subset
with 32 passed, 0 failed and exit zero.

```sh
cargo test --locked --offline --release -j1 --lib partition:: -- --test-threads=1
cargo test --locked --offline --release -j1 --test output --test runtime -- --test-threads=1
cargo test --locked --offline --release -j1 --test run infinite_loop_hits_fuel_limit -- --exact --test-threads=1
cargo test --locked --offline --release -j1 --test run zero_deadline_traps_before_guest_initialization -- --exact --test-threads=1
```

Partition 3: the new threshold/explicit-limits and contiguous/oversized
batch unit tests, and package placement. Output 5: the new actual
small-window module with invalid bodies after the first batch compares
first errors and output preservation across jobs 0, 1, 4 and 64.
Runtime 22, including budget trap boundaries. CLI exact 2: actual
default-generated and built tiny guests verify FuelExhausted and
DeadlineExceeded. Raw local log SHA-256
`5aa1f2ab2ce3829e20f1fa915076e140b140cd087c0c36d7719f9fe1013a444d`.
The B1 release compiler SHA-256
`161f27c9cbb5418bbbe5cba11caf0c1e055ac5e340e1cac50610c4285784ec03`
remained unchanged. These passes are separate from the failed
performance-adoption gate and the remaining full-suite/formal obligations.

## Independent worker ceiling B2

Same post-WASI baseline as B1. Source-only patch
`78356ee3f135d1f8837a7d1cdd12b26b785ced76a15b00210d836ffce10c3d63`;
actual evaluation
`bfc4d69a13a70b8e151cb0814c5be0852c863ccb5ddf41d90354a4dfcb1a1c21`
with identical source tree. The [actual root build receipt](batch-b2/candidate-build.json)
SHA-256 `3d9107ec110c7465bc55e6291bbcd69f453a1e936d98f39a9c337eb40f2b8655`
binds the exact new release binary. The prior baseline and independent
B1 executable hashes were preserved. B2 changes only small automatic
worker concurrency to at most five, keeping the B1 batch limits.

- [Metadata](batch-b2/metadata.json), [schedule](batch-b2/schedule.json),
  [warmups](batch-b2/warmup.jsonl), [completion](batch-b2/completion.json),
  [validator result](batch-b2/validator.txt).
- Raw 352 rows, eight chronological 44-row files:
  [1](batch-b2/round-1.jsonl), [2](batch-b2/round-2.jsonl),
  [3](batch-b2/round-3.jsonl), [4](batch-b2/round-4.jsonl),
  [5](batch-b2/round-5.jsonl), [6](batch-b2/round-6.jsonl),
  [7](batch-b2/round-7.jsonl), [8](batch-b2/round-8.jsonl).
  Concatenation SHA-256
  `da239bef0081963fb4abff1c4929da64c44e8dfd592d02d0f6cc3ebbbf73ba7b`.
- [176 paired ratios](batch-b2/pairs.jsonl), SHA-256
  `35942756515217f9092d1b1d8e65c7d55d752ebd5e4abd206e951282f3e21d07`.
- [16 equal complete output trees](batch-b2/tree-receipts.jsonl),
  SHA-256
  `1bb4a15ca5597db8b7d678cba0511804f79d343b4bd35bc524049050e5c631f7`,
  identical digest to B1's against the same baseline.
- [Summary distributions](batch-b2/summary.json), SHA-256
  `0a04f8607cd45ba694d9d869d2eb84bb58fbacb880d9efd9ac532185ee47528e`.
- [Driver](batch-b2/driver.py), SHA-256
  `e3afa404c175d25110e9a75d6224e11f047e102869309a9d94472e6c4f6cb3c8`.

All 40 full-module B2 RSS samples meet 20×; Lua median 19.215
and maximum 19.739. The four other workloads meet provisional paired
time limits across both scopes, but Lua full-module paired time
median 1.136 exceeds the provisional 1.10 limit. The direct B1/B2
Lua full and filtered paired time medians are 0.971 and 0.850,
with paired RSS medians 0.912 and 0.922. A/A time control 47/80
outside ±5%; no samples are excluded. This is a promising but
not adopted candidate, pending reproducibility of the RSS and time
results and further phase-level investigation.

### B2 selected release tests

Exact eval `bfc4d69a13a70b8e151cb0814c5be0852c863ccb5ddf41d90354a4dfcb1a1c21`
(tree `f15479fd7f753a8ae975e74fe0c1450778dc1ee06d05b29935bff7a64f997447`)
ran the same four selected test commands as B1, with ordinary root
recompilation, locked offline Cargo, release profile, one build job and
one test thread per command. All 32 selected tests passed, zero failures,
exit zero.

- Partition 3: five-worker ceiling only within small automatic window,
  explicit limits retained, oversized singleton/contiguous batch.
- Output 5: actual small-window module's late error equality and prior
  output preservation across jobs 0, 1, 4, 64.
- Runtime 22: budget traps and other runtime regressions.
- CLI exact 2: actual default-generated and built tiny guest,
  FuelExhausted and DeadlineExceeded.

Raw local log SHA-256
`b08ab81da2610f742b32975294e16b49a847af06ed5020945733f8fafbdae4d4`.
The measured B2 release compiler SHA-256
`b8135b0975a66377d4c51a6be92362c297747e669abb4c2950d19d2c29b9c7fd`
remained unchanged after tests. The full suite, general formal proof
and the performance adoption decision remain separate.

## Independent B2 repeat

The same exact measured post-WASI baseline, B1 and B2 binaries
were reused following the 32 passing selected B2 release tests.
Only the prespecified schedule seed changed (20270103 versus
20270102). An independent repeat rather than a selected favorable
run: all 352 timed rows, 176 pairs, 22 non-timed warmups, 32 strict
report validators, 32 direct Lua row checks and 16 full-tree
comparisons completed, no exclusions.

- [Metadata](batch-b2-repeat/metadata.json), [schedule](batch-b2-repeat/schedule.json),
  [warmups](batch-b2-repeat/warmup.jsonl), [completion](batch-b2-repeat/completion.json),
  [validator result](batch-b2-repeat/validator.txt).
- Raw chronological 44-row files:
  [1](batch-b2-repeat/round-1.jsonl), [2](batch-b2-repeat/round-2.jsonl),
  [3](batch-b2-repeat/round-3.jsonl), [4](batch-b2-repeat/round-4.jsonl),
  [5](batch-b2-repeat/round-5.jsonl), [6](batch-b2-repeat/round-6.jsonl),
  [7](batch-b2-repeat/round-7.jsonl), [8](batch-b2-repeat/round-8.jsonl).
  Concatenation SHA-256
  `a0bb6f6bed91ebb27ac3ba0c515fd59f9c7ba76573ada7178ef306ba1f7b27b5`.
- [176 paired ratios](batch-b2-repeat/pairs.jsonl), SHA-256
  `fba6d33e8feea3127aa145f57233d997c66f50c68dcc8ef1fef032bd1ca18dfb`.
- [16 equal complete trees](batch-b2-repeat/tree-receipts.jsonl),
  SHA-256 `1bb4a15ca5597db8b7d678cba0511804f79d343b4bd35bc524049050e5c631f7`,
  same as previous B1 and B2.
- [Summary](batch-b2-repeat/summary.json), SHA-256
  `153e3028fb7cc46ff9a5d8efc08d87da367a79b686ac72448697874c1ffd1d88`.
- [Driver](batch-b2-repeat/driver.py), SHA-256
  `6377a664b3f37a87ef546f2335b7f0dc4713cbb9c9fc32f9a1297391b8a28fc5`
  (only seed change relative to B2's first driver).

Lua's repeat median RSS is 20.282, with only 1/8 samples
≤20×; the previous all-40 full-module RSS result did not
reproduce. Lua's paired full time median 1.149 again misses 1.10.
Both independent runs plus all previous experiments remain
recorded. B2 is not adopted despite selected correctness tests
passing; phase-level evidence is needed to select targeted
resource improvements without arbitrarily changing the goals.

## Inert candidate source differences for reproducibility

The following are repo-relative, full-index, zero-context patch documents for the
rejected experimental candidates, not applied source changes. They
preserve the exact tested deltas independently of retaining an
experimental checkout. The exact recorded base is required for any
deliberate reproduction of these zero-context deltas. None is an approved or automatically applied
patch. B2 is one delta on the B1 candidate tree, not a patch to main.
Use the recorded compiler build and measurement receipts to reproduce
the corresponding experiments; they remain rejected.

- [adaptive-actual patch](adaptive-actual/source.patch), SHA-256 `ca856d0cc0de24849efec792d708a9904d0a90ff8744efa363e46c436eef240d`.
  Base commit `e74ca58087b5dff139d1a8915709b15fed8e4d94e13c2eb4f6950b3a314ee8e8`, tree `5db801dfac4b5970f5c903c58f1c1c71ef378a0a30869abc998b7fa6c8890b0f`.
  Candidate commit `e73cb8dd87b5f1154188300eb1b4e7c97c90874eca8e9321fecf5a121b54626a`, tree `eeb289c0428bbe025e09a4a9a2d9e15873933743d7290ef3d86575168b381f01`.

- [batch-b1 patch](batch-b1/source.patch), SHA-256 `8bbfb33b52f3d30b1de4e24a34466d45f342066289ddffb1bcf7d469bbf82a42`.
  Base commit `e1beb99500c5e38a41998d540fe7c48b2c16fcb5913eb882bbbd6d56f7c82630`, tree `5ba0b2166edcde9bd02e6372b1e1e9f0df3f20e052f3eba5c2b3edee23f74454`.
  Candidate commit `e6875067ca3c881529501dbc5314066123fa7028ff23ec161982248cf7b5aec7`, tree `cbbe7a1aa799737005d11c85db6996f54c075c3970625cc59f08c22fa2ee02ee`.

- [batch-b2 patch](batch-b2/source.patch), SHA-256 `1d215e1de83b849087716e7cf76a28eef35600a6f4679bca933b6ce773e85c5f`.
  Base commit `e6875067ca3c881529501dbc5314066123fa7028ff23ec161982248cf7b5aec7`, tree `cbbe7a1aa799737005d11c85db6996f54c075c3970625cc59f08c22fa2ee02ee`.
  Candidate commit `78356ee3f135d1f8837a7d1cdd12b26b785ced76a15b00210d836ffce10c3d63`, tree `f15479fd7f753a8ae975e74fe0c1450778dc1ee06d05b29935bff7a64f997447`.

## Lua generation phase diagnostic

Instrumented **diagnostic-only** compiler, source patch
`e9445cd665b9c3b57d4417cee437b1881d57d488bf61f40b8a3b9ce55b2aa44c`,
actual eval `0f0244d9ec7819c11d18d7df7b740c3a2b2ec6b6a0ceb6fcd18ac4e25e7786fd`
with identical tree `f82e4116065d96353fb55766e17eb6ab2930df9774650f163b39b68910f89704`.
[Build receipt](generation-phase/probe-build.json) SHA-256
`4aefcad9ea6008d13c0dcdcded377dd612cbd489c7d908cec2d7c1d6b6b68a21`;
[inert diagnostic full-index zero-context patch](generation-phase/diagnostic.patch)
SHA-256 `7920629c882315506ce6641d05aeea1a2f2720d1d1d16770b8e90ff05f1520c1`, exact base B2 source commit
`78356ee3f135d1f8837a7d1cdd12b26b785ced76a15b00210d836ffce10c3d63`
tree `f15479fd7f753a8ae975e74fe0c1450778dc1ee06d05b29935bff7a64f997447`.
The patch is not automatically applied or production source.

Initial v1 attempt: [failure explanation](generation-phase/failed-monotonic/README.md)
and [35 raw events](generation-phase/failed-monotonic/events.jsonl)
SHA-256 `f1237bdcf8c536367459a373ad98992656ff1407d9220f46458e75aa0f1c45a2`.
[Reference trees](generation-phase/failed-monotonic/reference-trees.jsonl),
[metadata](generation-phase/failed-monotonic/metadata.json),
[schedule](generation-phase/failed-monotonic/schedule.json).
The original [v1 driver](generation-phase/driver-v1.py) SHA-256
`f4938cd341c44fd54d71d1982bc750577fbb98b36a8b962543b8b2b68ac9e1cf`
failed on an incorrect monotonic procfs snapshot assertion; no
completed diagnostic summaries for v1.

Full v2 rerun on same exact binaries and seed:
[driver](generation-phase/driver-v2.py) SHA-256
`ad4eea55b963f854b4d3225df1e76be8d5160f4dcaab8976bafc0ac8046c1b79`,
[metadata](generation-phase/metadata.json), [schedule](generation-phase/schedule.json),
[completion](generation-phase/completion.json),
[six exact production reference trees](generation-phase/reference-trees.jsonl)
SHA-256 `963c803533ce73c4839f261b48e97a548da878f51d4ae2a2ffdb15ff7b82519a`.

- Raw 930 phase events, chronological rounds
  [1](generation-phase/events-round-1.jsonl), [2](generation-phase/events-round-2.jsonl),
  [3](generation-phase/events-round-3.jsonl), [4](generation-phase/events-round-4.jsonl),
  [5](generation-phase/events-round-5.jsonl), 186 each. Concatenation
  SHA-256 `ce201c00090817eb639e36030712017a4ffe390b1593542184d1f62da97bcba9`.
- 30 run receipts, six per round
  [1](generation-phase/runs-round-1.jsonl), [2](generation-phase/runs-round-2.jsonl),
  [3](generation-phase/runs-round-3.jsonl), [4](generation-phase/runs-round-4.jsonl),
  [5](generation-phase/runs-round-5.jsonl). Concatenation
  SHA-256 `20a4762b8abca6eae4787e6e890f99266ba2e218662ab96e90d7ac93300b4f1c`.
- [Summary per policy/scope](generation-phase/summary.json),
  SHA-256 `204853ee5e5eca49a5241749f2383409d0b8c67607c883cd9353dc7ed1e229f4`.

All 30 instrumented trees match the exact corresponding production
reference trees. Seven sampled HWM decreases are explicitly retained;
max sampled HWM/RSS is not a precise allocation trace. The independent
wait4 peak is for the **instrumented** diagnostic process only.
The whole-process production benchmarks and original numeric gates
remain separate. Full-module retained finished-code capacity is
4,042,450 B in baseline and 1,883,472 B in both bounded policies.
The observed capacity slack motivates a targeted experiment rather
than changing thresholds or selecting prior favorable measurements.

## Independent compaction phase diagnostic

Diagnostic-only source `8f78b0914cde3448a00cce6e83390813f784365d3fc9cec308d5be49ad78ef30`,
actual eval `b9b42dde4362f8987dbb964989773289be73c3132520ecd05e7dba7887e3271e`,
tree `2504a376b5fee72508b47ac91275b531ebf17fa4d0e666e341b2af62c44a303b`.
[Actual build receipt](compaction-phase/probe-build.json) SHA-256
`7201ab27d192f8789332246bc86acce63896511759bd1fbe814007f68975a145`;
[inert diagnostic patch](compaction-phase/diagnostic.patch)
SHA-256 `c276cff865c795ff04edd045b131b791fc4742986535ef16d8e4f3f8233f5656`, exact base previous diagnostic source
`e9445cd665b9c3b57d4417cee437b1881d57d488bf61f40b8a3b9ce55b2aa44c`
tree `f82e4116065d96353fb55766e17eb6ab2930df9774650f163b39b68910f89704`.
No production adoption or automatic application.

- [Driver](compaction-phase/driver.py), SHA-256
  `8b03009479835d2e7ea784c9ffd5f78fb64548cc03dbac3ec56852eb1d9f34c4`,
  [metadata](compaction-phase/metadata.json), [schedule](compaction-phase/schedule.json),
  [completion](compaction-phase/completion.json),
  [two exact production reference trees](compaction-phase/reference-trees.jsonl)
  SHA-256 `264ea1c72bdeacf96af57ba075a819fab5bda0c082cdff43a9afb5ac79eb863c`.
- Raw 736 diagnostic events, 92 per round:
  [1](compaction-phase/events-round-1.jsonl), [2](compaction-phase/events-round-2.jsonl),
  [3](compaction-phase/events-round-3.jsonl), [4](compaction-phase/events-round-4.jsonl),
  [5](compaction-phase/events-round-5.jsonl), [6](compaction-phase/events-round-6.jsonl),
  [7](compaction-phase/events-round-7.jsonl), [8](compaction-phase/events-round-8.jsonl).
  Concatenation SHA-256
  `018d35217974318d49c5b43ff7496bb83576b2fdcd9bed1e9dd63536523bde26`.
- 32 actual diagnostic receipts, four per round:
  [1](compaction-phase/runs-round-1.jsonl), [2](compaction-phase/runs-round-2.jsonl),
  [3](compaction-phase/runs-round-3.jsonl), [4](compaction-phase/runs-round-4.jsonl),
  [5](compaction-phase/runs-round-5.jsonl), [6](compaction-phase/runs-round-6.jsonl),
  [7](compaction-phase/runs-round-7.jsonl), [8](compaction-phase/runs-round-8.jsonl).
  Concatenation SHA-256
  `cc01a8464b1986b8ff3004d9006137be73f7bbdb4a3dffb4c49fb0851bf8dd1a`.
- [16 diagnostic pairs](compaction-phase/paired-diagnostics.jsonl)
  SHA-256 `d3c2774bbc9b299447e1a14fe5971ad3deeaf05c846f2da66c5cc049420e3a7c`;
  [paired summary](compaction-phase/paired-summary.json)
  SHA-256 `5f20e08eabad0650dcf6c11b1927f3214cb1a027ec13a374813affeb11a020db`.
- [Per-policy summary](compaction-phase/summary.json) SHA-256
  `444bef68f1717569d21a9f829af2de32a03167caef8ce4d6f5a7664a7e53773c`.

All diagnostic output trees matched the exact ordinary baseline
references. Full-module retention capacity ratio 0.694 and whole
instrumented wait4 peak ratio median 0.947 (all eight pairs lower);
instrumented time ratio 1.046 with considerable scatter. No trim
in filtered negative control. These support a normal independent
compiler candidate but are not measurements of its official
performance; the instrumented peak remains above 20× and no
candidate adoption follows from this diagnostic.
