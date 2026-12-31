# Rejected normal finished-string compaction experiment

This is a retained experimental source patch and complete measurement evidence, **not an installed optimization**. The inert patch uses full object indexes and zero context (`git apply --unidiff-zero`, only after the exact base identity is checked), avoiding irrelevant patch-context whitespace in the evidence archive. Its full-context rendering SHA-256 before archive packaging was `f9cccf46e2523448fce1664ad3a3cb57a42b9898fba0c893d33c0518a1a22eb4`.

The candidate retains the original worker and batch policy. In automatic, unfiltered generation whose encoded body total is 128–512 KiB (inclusive), it calls `shrink_to_fit` on completed function, shared helper and fragment strings only when slack is at least 4096 bytes and at least a quarter of length (integer ceiling). Explicit jobs and filtered entries bypass the policy. There are no production phase probes.

- Comparison base: remote `8cc8965184307254d983faa7bd70a0c7a4aa6a9b6844c43ef9c9e83c618af544`; matching local `b5ba8f37411d418045660ba651f78b7dc4b63ad58d0a239e74a4fd21591b3c05`, tree `679e3b00459a58b35a86fa9409362cd8b04413f48b8f4cdcef891dd08348fd7e`.
- Actual baseline binary source: `e1beb99500c5e38a41998d540fe7c48b2c16fcb5913eb882bbbd6d56f7c82630`; compiler source, manifest/lock/config, embedded recipe inputs/LICENSE and measurement scripts have byte-identical tracked contents to the comparison base (scope enumerated in each metadata receipt; other tree contents differ). Baseline release SHA-256 `fbf8c91bd8411a6f17fbd01a7c8f981bcd9c328b06e40a573a6201edefdc6202`.
- Actual candidate `559e93dfa9b64eb09dd1145e07809a6de0cedd1c845955b1510957f38e98c51e`, tree `7ca7d554c7c0234b503a5a6911f1d7d125b98ee803f2b35c83a0d5764c6f0fae`, compiler SHA-256 `e2c14f42f16645cde4aae763688a2d2fa82c2729b17a1c340c8c95035032fbbf`. Genuine fresh ordinary Cargo root/dependency compilation, 2m00s, release thin-LTO/codegen-units=1, Rust 1.101.0, mold 3.1.0, `--locked --offline --release --bin igata -j1`. Candidate and old diagnostic/normal binaries were separately preserved. No forced Cargo cache freshness.
- Under the workspace capacity constraint, the fresh target used independently bounded tmpfs scratch (max new 162,746,368 bytes of 200 MiB budget; observed minimum available RAM 8,169,287,680 bytes), and an exact byte copy of the compiler was retained in durable storage. Both arms generated into fresh tmpfs directories during this experiment. Do not equate absolute timings with earlier workspace-filesystem runs or other hosts.

## Preregistered experiment

Both A/A and A/B adjacent-pair experiments were completed in a coordinated quiet window. Each fixed seed (20270106 and 20270107) has eight rounds of ten cells (five identical pinned Wasm inputs × full/entry-filtered scopes), balanced 4/4 within-cell arm orientation per pair kind, a shuffled block order, twenty warmups, 320 timed rows, 160 pairs and 16 complete output-tree comparisons. All 640 rows, 64 independent ten-row report validations, 320 adjacent pairs and 32 tree checks passed their structural gates; there were no sample exclusions. The paired time gates below use full `elapsed_ns`. Initial throughput, RSS and source-size gates use integer input/output/peak values before rounding. The historical input receipt is retained only for its fixed fixture hashes, sizes and arguments, not as the measured baseline of these comparisons.

The prespecified initial full-module medians are speed ≥10 MB/s, peak RSS/Wasm ≤20, generated Rust/Wasm ≤30. Separately, the experimental paired-time median must be ≤1.05 for non-Lua full and filtered cells, and ≤1.10 for both Lua scopes. Both seeds must satisfy these tests with complete-tree equality. Initial all-trial outcomes remain separate. Long-term goals (100 MB/s, 5× RSS, 10× generated Rust) are unchanged.

| Seed | Workload/scope | Baseline MB/s median | Candidate MB/s median [min,max] | Baseline RSS× median | Candidate RSS× median [min,max] | Candidate RSS ≤20 | Candidate source× median | Paired time median [min,max] | Gate |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| 20270106 | mpy full-module | 14.546 | 17.597 [11.079,18.404] | 13.206 | 13.602 [13.373,14.194] | 8/8 | 11.155 | 0.825034 [0.609,1.111] | pass |
| 20270106 | mpy entry-filtered | 59.159 | 60.633 [25.482,71.266] | 6.184 | 6.485 [6.232,6.591] | 8/8 | 0.200 | 0.951984 [0.831,2.183] | pass |
| 20270106 | qjs full-module | 17.845 | 18.316 [13.602,19.516] | 14.664 | 15.192 [14.789,15.500] | 8/8 | 10.811 | 0.967407 [0.716,1.383] | pass |
| 20270106 | qjs entry-filtered | 63.448 | 68.145 [58.850,69.851] | 6.068 | 6.379 [6.130,6.511] | 8/8 | 0.192 | 0.934850 [0.732,1.089] | pass |
| 20270106 | graphviz full-module | 20.911 | 21.568 [9.503,22.725] | 9.927 | 10.296 [9.995,10.449] | 8/8 | 9.517 | 0.996105 [0.706,2.062] | pass |
| 20270106 | graphviz entry-filtered | 58.930 | 59.369 [46.293,67.142] | 5.779 | 5.980 [5.856,6.144] | 8/8 | 0.207 | 1.018388 [0.758,1.250] | pass |
| 20270106 | sqlite3 full-module | 15.046 | 15.401 [8.939,16.577] | 14.716 | 14.914 [14.471,15.205] | 8/8 | 11.461 | 0.982932 [0.963,1.519] | pass |
| 20270106 | sqlite3 entry-filtered | 48.131 | 52.492 [38.055,55.440] | 7.688 | 8.041 [7.800,8.242] | 8/8 | 0.283 | 0.891682 [0.799,1.312] | pass |
| 20270106 | lua full-module | 16.562 | 16.831 [8.859,18.502] | 22.913 | 22.074 [21.401,23.779] | 0/8 | 9.499 | 0.983030 [0.751,1.221] | FAIL |
| 20270106 | lua entry-filtered | 50.510 | 45.461 [31.807,52.749] | 11.838 | 12.327 [12.154,12.752] | 8/8 | 0.433 | 1.101423 [0.742,1.693] | FAIL |
| 20270107 | mpy full-module | 18.293 | 17.454 [13.402,19.276] | 13.291 | 13.824 [13.234,13.934] | 8/8 | 11.155 | 1.012641 [0.688,1.403] | pass |
| 20270107 | mpy entry-filtered | 64.162 | 60.252 [46.102,64.354] | 6.217 | 6.505 [6.291,6.595] | 8/8 | 0.200 | 1.065065 [0.960,1.496] | FAIL |
| 20270107 | qjs full-module | 17.674 | 17.504 [16.377,19.981] | 14.753 | 15.013 [14.959,15.528] | 8/8 | 10.811 | 0.969292 [0.475,1.216] | pass |
| 20270107 | qjs entry-filtered | 65.877 | 69.411 [50.830,75.333] | 6.200 | 6.374 [6.287,6.450] | 8/8 | 0.192 | 0.943501 [0.866,1.323] | pass |
| 20270107 | graphviz full-module | 20.058 | 19.621 [9.682,23.589] | 9.916 | 10.275 [9.911,10.392] | 8/8 | 9.517 | 1.023008 [0.818,2.111] | pass |
| 20270107 | graphviz entry-filtered | 65.123 | 60.129 [56.091,69.628] | 5.845 | 6.007 [5.921,6.076] | 8/8 | 0.207 | 1.026974 [0.790,1.234] | pass |
| 20270107 | sqlite3 full-module | 15.433 | 14.137 [11.891,16.610] | 14.644 | 14.970 [14.480,15.254] | 8/8 | 11.461 | 1.076121 [0.902,1.327] | FAIL |
| 20270107 | sqlite3 entry-filtered | 49.698 | 50.893 [37.971,55.547] | 7.877 | 8.111 [7.791,8.251] | 8/8 | 0.283 | 0.980234 [0.860,1.310] | pass |
| 20270107 | lua full-module | 15.327 | 15.404 [14.654,17.538] | 22.803 | 22.287 [21.605,22.976] | 0/8 | 9.499 | 0.967604 [0.837,1.120] | FAIL |
| 20270107 | lua entry-filtered | 58.028 | 55.910 [25.015,60.380] | 11.771 | 12.378 [12.138,12.587] | 8/8 | 0.433 | 1.003711 [0.806,1.096] | pass |

## Decision: reject

The ordinary candidate reduced Lua full peak RSS medians from 22.913× to 22.074× and from 22.803× to 22.287× in the two independent seeds, but **none of the sixteen candidate Lua full samples met 20×**. Its full-module throughput medians cleared 10 MB/s on all five workloads, while some individual samples did not. Both seeds cleared the initial full median gate for four of five workloads only. Lua full paired-time medians were 0.983 and 0.968; seed 20270106 failed the exact filtered Lua time limit (just over 1.10), and seed 20270107 failed filtered MicroPython and full SQLite time limits. A/A control ratios outside [0.95,1.05] occurred in 61/80 and 53/80 pairs, so single-window timing differences are highly confounded. Non-Lua and filtered paths also showed modest increases in RSS from the binary/host experiment despite being outside the policy region; do not infer causality from these observations.

The diagnostic before this experiment observed a substantial decrease in allocated string capacity, but the actual normal process showed a much smaller change in RSS and still missed the initial target. Shrinking finished strings does not ensure the allocator releases resident pages. No source adoption is warranted, and neither the diagnostic nor this experiment establishes the global initial or long-term performance requirement. Next investigation should distinguish pre-lowering/file/metadata residency and allocation prevention (rather than arbitrary worker/batch cap sweeps), and validate any narrow independent change against the same unmodified gates and complete-tree equivalence.

## Raw evidence integrity

Concatenate `rows-round-1.jsonl` through `rows-round-8.jsonl` (and likewise `pairs-round-*`) in numeric order to reproduce the exact original streams; each line is unchanged. `original-raw-sha256.json` records original per-seed file hashes. `driver.py` is the actual preregistered measurement driver; `timing-monitor.json` and `candidate-build.json` are unmodified. Only private machine-specific paths in the archived start receipt and build log are redacted; original digests are retained in receipts. No benchmark or candidate has been accepted or merged. Focused runtime/output tests are separately recorded below; this measurement alone does not prove correctness.

## Individual full-module outcomes and actual focused tests

Each seed has 40 full candidate samples. The exact per-sample gate counts (speed ≥10 MB/s, peak RSS ≤20×, source size ≤30×), separately from median gates, are:

| Seed | Speed | RSS | Source size |
|---|---:|---:|---:|
| 20270106 | 37/40 | 32/40 | 40/40 |
| 20270107 | 39/40 | 32/40 | 40/40 |

Functional evidence for the rejected source is independent of the performance decision. All focused tests actually ran using ordinary Cargo on the exact candidate compiler source/lock, in the separately bounded fresh target. Three compaction unit tests (region/short-circuit boundaries, absolute/relative capacity thresholds, preserving UTF-8 text and metadata) and one existing partition test passed; output tests 5/5 passed including the new actual synthetic 160-function module with encoded bodies in the eligible window and whole emitted file-tree bytes equal to jobs 1 and 4; runtime tests 22/22 passed; actual generated CLI fuel exhaustion and zero-deadline trap tests both passed. Total: **33 passed, 0 failed, 0 ignored**. This is not the entire conformance suite or a general proof. The test executables were genuinely compiled in the ordinary target; each subsequent exact filter legitimately reused that same executable.

The focused-stage receipts are unmodified. Logs have private machine-specific paths redacted and trailing blank lines removed; exact original hashes are in the receipts. Maximum observed new tmpfs scratch across the test stages was 198,545,408 bytes, below the approved 200 MiB bound, and no boundary interruption occurred. The exact normal compiler hash remained unchanged; the prior production, diagnostic and cache artifacts were not deleted. The candidate remains rejected even though these tests and all generation-tree checks passed.
