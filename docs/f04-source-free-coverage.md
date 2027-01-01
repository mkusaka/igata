# F04: selected generated-artifact proof reuse

Read-only snapshot of main `12fda8c6dce7941341adf81806590e8dad0ef9527a00ae6bd48978b8e1029bbc`. Historical receipt counts are reported separately; they are not unique theorem totals or a fresh aggregate pass.

## Actual source-free clients

Each row has an actual selected-model/fragment proof export and a downstream verifier importing its metadata, with no producer source in the client. The entries do not establish native Instance, arbitrary Wasm, current runtime, or general compiler correctness.

| Receipt | Selected identity | Producer / client (verified,0) | Intended client failures / identity/shape controls |
|---|---|---|---|
| [Chain](../verification/downstream_chain_initial_evidence.json) | exact chain | 105 / 1 (two calls) | 2 / 2 |
| [Typed scalar](../verification/typed_scalar_sidecar_evidence.json) | WideLow index1/f1 | 5 / 1 | 3 / 4 |
| [Typed bitcount](../verification/typed_bitcount_sidecar_evidence.json) | HighZerosAlias index6/f0 | 31 / 1 | 3 / 5 |
| [Typed division](../verification/typed_division_sidecar_evidence.json) | SignedWide index5/f5 | 16 / 1 | 5 / 5 |
| [Typed store](../verification/typed_store_sidecar_evidence.json) | Second index1/f0, global module | 5 / 2 | 3 / 5 |
| Same store receipt | Second index1/f0, distinct memory module | 16 / 1 | 3 / 5 |
| [Historical W03 discriminant](../verification/w03_discriminant_sidecar_evidence.json) | exact historical helper | 3 / 2 | 1 / 10 |
| [Historical W03 debit](../verification/w03_debit_sidecar_evidence.json) | exact historical helper | 8 / 1 | 2 / 11 |
| [Historical W03 number](../verification/w03_number_sidecar_evidence.json) | exact historical helper | 17 / 2 | 2 / 11 |

These are nine selected producer/client pairs, not nine unique independent Wasm theorems. The last three use historical recorded-receipt gates in the aggregate; fresh tool execution/binaries are not inferred. The number initial 15/1 attempt and partial export remain unaccepted. The old signed division strict consumer-marker failure was superseded only by verified source-free retry on unchanged metadata.

## Actual target proofs with remaining reusable-client gaps

- [Typed scalar](../verification/typed_scalar_initial_evidence.json): CmpAlpha(0) and CmpBeta(2) share f0; SignedNarrow(3) is f3; WideLow(1) f1 is the only sidecar. Four exports/three targets, 36 reported obligations/26 distinct target-run obligations and 8 mutations; ordinary 3264 cases. WideLow separate ordinary 32 two-call cases (64 calls).
- [Typed float](../verification/typed_float_initial_evidence.json): ReadPayload(0) and PayloadAlias(4) share f0, RebuildFloat(1)/f1, ReadDouble(2)/f2, RebuildDouble(3)/f3. Four actual targets 7/0 each, eight wrong-value/fuel controls, five binding controls, ordinary 216 per export (1080 total). FloatBits independent source export 307/0 is a dependency, not an exported target proof. No accepted target source-free package in the reviewed receipt set.
- [Typed bitcount](../verification/typed_bitcount_initial_evidence.json): seven exports/six targets, each31/0 and two mutations; HighZeros(0) shares f0 with the selected alias(6) but its wrapper/identity is distinct. Ordinary11340 cases retained; five other targets remain without selected source-free clients.
- [Division](../verification/typed_division_initial_evidence.json): seven exports/six targets; four unsigned 6/0 and two signed 16/0,20 intended negatives, ordinary12096. AgainNarrow(6) shares f0 with NarrowQuot(0). Only SignedWide has metadata-only reuse; unsigned quotient/remainder, trap and fuel clients and aliases remain distinct.
- [Mixed control](../verification/typed_control_initial_evidence.json): Pick(0)/f0 actual5/0 and RepeatUntilZero(1)/f1 actual6/0; [failure fuel/progress](../verification/countdown_failure_initial_evidence.json) and [full frame](../verification/countdown_failure_frame_evidence.json) strengthen countdown to7/0 each with two intended failures each. Historical ordinary328 cases (55/273). [Fresh source-free attempt](verification-evidence/mixed-control-sidecar-diagnostic-actual-rejected.json) run53059181274 rejected at Pick/positive summary_count; no measured inner proof verdict, no accepted new sidecars or ordinary gate. Separate [historical fixed countdown](../verification/wasm_countdown_dispatch_frame_evidence.json) actual175/0,3 negatives, no native or consumer proof. Source-only branch range theorem is separately tracked; no emitted/bundle claim.
- [State](../verification/typed_store_initial_evidence.json): independent global and memory modules each First(0)/Second(1) share their own f0. Actual21 target obligations and4 intended negatives across both. Only Second in each module has sidecar; First named binding and joint stateful composition are open. Ordinary72+768 cases retained. [Manifest-only cross-pin check](../verification/typed_store_cross_pin_evidence.json) restores exact historical identity bytes, two own preflights/two opposite refusals, no full bundle access, compilation, or solver.
- [Exact memory](../verification/memory_initial_evidence.json): fused dispatcher and six helper117/0,2 exact negative variants116/1; ordinary384. [Address/window helpers](../verification/memory_helpers_initial_evidence.json) 2/0,2 intended negatives, other native load/store unsupported in that particular cut. No standalone reusable helper/width package in these receipts.
- [W03 span](../verification/w03_span_evidence.json): historical exact executable calculation9/0,10/3 strict negative control with reused proof support; not source-free client or real memory access. [Realloc](../verification/w03_realloc_contract_evidence.json): generated 213-byte two-write fragment overlay184/0; source-graph client186/0 and 186/3, fifteen derivation controls. Identical fragment occurrences in f3/f8 are not full-function alias evidence. Source client imports proof source, not a binary metadata-only package.

## Package and ordinary boundaries

Bound metadata packages use external identity pins connecting admitted input, compiler/decoder, emitted body, overlay, ordinary tree, model and artifact digests. Digest/manifest checks are observable guards, not signatures, universal cross-version compatibility, or a substitute for a client proof. The independent source-model export164/0, FloatBits307/0 and [official Verus-TLA dependency](../verification/tla/upstream_initial_evidence.json)145/0 are model/library results. Actual bounded Kani [signed remainder](../verification/kani_signed_rem_hosted_evidence.json) two lanes292 properties/5 covers each and eight targeted mutants, [float sign](../verification/float_sign_hosted_evidence.json) six lanes2034 checks/38 covers/18 targeted negatives, [integer memory width](../verification/memory_widths_hosted_evidence.json) eleven lanes6292 checks/66 covers/44 targeted negatives are not Verus target package exports or general theorems. Ordinary regression counts and model proof counts are not sidecar counts. Historical proof-only separation in the selected artifacts is not universal binary identity or measured runtime overhead.

## Independent next targets

1. PayloadAlias/ReadPayload: one actual canonical f32 bit-payload body, distinct named wrapper identity including alias, source-free value/frame/partial fuel contract. No new generation yet.
2. NarrowRem: independently admitted actual i32_rem_u, existing6/0 and1728 ordinary cases; source-free low32 zero-divisor, partial fuel3 scratch, final fuel4 and unsigned result. Existing signed sidecar does not admit it.
3. W03 realloc: existing WAT-derived two-write contract and proof-source client are a good metadata-only reuse candidate, but **held**. Historical original source receipt identifies compiler857ebf38 and part ea6c80c4; [later genuine ordinary two-child run](verification-evidence/w03-env-children-hosted-observation.json) uses same WAT but compiler d366401f, and does not establish complete current generated-part/occurrence provenance. No known authorized genuine current artifact with those roles; no recreation or retrieval of old output. Future actual proof requires real current artifact and independently accepted shape/identity first.

This audit read public source/receipts only. No new generated artifacts, proofs, test runs, binary publication, or CI changes.