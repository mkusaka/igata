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
