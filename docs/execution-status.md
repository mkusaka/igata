# Acceptance and integration ledger

The project is incomplete while any accepted requirement is unimplemented,
unverified, or blocked. A successful CI run, a completed work package, or a
successful example is not a project completion gate. Integrate independent
working slices first and return to deferred detail before declaring completion.

Status meanings: **READY**: next executable task; **IN_PROGRESS**: work or
reconciliation underway; **LOCAL_PASS**: a local check passed;
**INTEGRATED**: implementation on main with only partial acceptance evidence;
**VERIFIED**: the stated acceptance condition has evidence; **DETAIL_DEFERRED**:
a bounded missing detail to revisit; **BLOCKED**: a specific dependency prevents
this row from advancing. Only VERIFIED counts as satisfied. Revalidate affected
rows on the delivered revision; evidence of a different tree or a skipped check
does not transfer automatically.

## Existing-work reconciliation (phase 0)

The baseline is [b0f955fe](https://github.com/mkusaka/igata/commit/b0f955fe8143e4810a2909e4304628ea95230e93212061ad3d9a67180b6d6052).
Its [push CI](https://github.com/mkusaka/igata/actions/runs/52858362528) reported
nine successful jobs. Paired generation measurements and their artifact upload
were skipped. The prior closed PR's head is already an ancestor of this baseline.

The initial repository inventory had 526 remote branches, 909 commits not
reachable from main, and 524 commits changing only the old temporary
integration workflow. Do not merge historical branch tips or temporary test
workflows indiscriminately: many source changes were reapplied, consolidated,
superseded, or tested with another runner. Review genuine outstanding changes,
dependencies, and failures individually. Do not overwrite newer main changes.

| Outstanding work | State | Evidence and next action |
|---|---|---|
| Dynamic linking and per-agent TLS | INTEGRATED | Reconciled 3b6b601 and 3cb0d17, local dylink tests (5 normal and 1 opt-in Clang test), fmt and Clippy passed. [f6849762](https://github.com/mkusaka/igata/commit/f6849762ef21840d58003e680eed50b039040f8bdf1a02b44119f381c070df8b) has the tested tree. See [dylink](dylink.md). |
| Shared proposal syntax, suspension, GC text and static providers | INTEGRATED | Reconciled 6709ced, 4ccd576, 36f8176 and 65c5966. The combined tree at f02f40a passed fmt, Clippy with wit/all targets, 3 generated component tests, 2 continuation tests, 4 core linking tests and 2 spec harness tests. A subsequent independent prefix run passed 10 of the 13 additional inputs (135 invocations, 151 negative cases, zero unsupported on those ten). The shared-i31 assertion was subsequently fixed and its 65 invocations passed, with no unsupported directives. The shared-global initializer fix then passed all 26 negative cases in that declaration/validation fixture, with zero unsupported. The historical shared-builtins fixture then passed after profile-specific projection and strict negative checks. All 13 added fixtures individually passed (200 invocations, 179 negative, zero unsupported in total). The passing manifest is now 330 scripts; the expanded whole-cohort run remains open. |
| GoogleSQL collation and grouped threshold | INTEGRATED | Reconciled 40a3128 and e97d983 in e3e44d6 and 1b8ec12. Actual generated 256-shard Rust library: 277 passed, zero failed, four ignored (854.14 seconds); CLI built and every assertion in the script passed. See [workload evidence](large.md). The integrated SQL files match the tested local source, while the newer combined compiler tree and full CI still need verification. |
| GoogleSQL deferred aggregate evaluation | INTEGRATED | The repair at 8fb1a9a restored the failing aggregate-routine case. Six focused reference checks passed, then the actual generated Rust guest with four new exports passed the same six focused cases (0 failed, 276 filtered) after regenerating the root; all 256 existing group sources were identical and normal Cargo reused their artifacts. Full updated library and CLI runs not done; the previous 277-case and CLI pass belongs to 1b8ec12. |
| GoogleSQL opt-in private-release provider | INTEGRATED | [Historical generated SQL job](https://github.com/mkusaka/igata/actions/runs/52783738782/job/163379002705) failed an aggregate-routine case. The recovered trusted provider/optional OpenDP code, fixed dependency lock, and same-root actual generated feature-off (5 focused passed) / opt-in (7 focused passed) now hold. Full updated generated library/CLI, combined compiler and privacy assurance remain open. |
| Other historical candidate branches | DETAIL_DEFERRED | Source commits were compared through patch identity, new paths, and added declarations. Earlier named core linking, direct GC waits, numeric stream copies, bounds reuse, tag identity and provider binding have newer implementations. Do not reapply obsolete versions; evaluate any remaining behavioral gaps with their acceptance rows. Temporary CI-only branches are not product changes. |

All identified genuine historical feature series in this inventory are now
reconciled in bounded working slices. Historical duplicate/obsolete source
commits and temporary branch-only workflows were deliberately not merged;
this does not claim that every possible historical branch behavior or
unknown unpublished local change is accepted. Continue the actual DuckDB
loader and SQL lifecycle, repeated performance measurement and improvement,
independent source/compiler and actual generated formal proofs, and native
runtime/tooling refinement; return to WASI, bindings, reproducible recipes,
platform execution and all remaining acceptance rows. No local smoke,
completed historical branch, or queued/canceled CI constitutes completion.

### Remaining SQL reconciliation

- **Collation and grouped threshold:** 40a3128 and e97d983 were reconciled
  with current generated export discovery and inventory checks. Their
  combined tested local source at 1b8ec12 passed the actual generated
  library and CLI script, including collation, bounded distinct
  contributions, catalog inventory, existing aggregate routines and
  extended vector cases. The integrated SQL sources are byte-identical;
  separately rerun the combined compiler revision. Exact threshold
  aggregates are not differential privacy.
- **Conditional aggregate evaluation:** 477bbfd globally enabled three
  analyzer feature flags. The pinned guest rejects the existing conditional
  aggregate UDA in the feature-on run (the scale routine's COALESCE of SUM).
  d1e5dac merely fixes the expected shape of a different grouped test. Restore
  the existing routine behavior while implementing deferred errors only where
  the analyzer supports them. Use structured error classification instead of
  recognizing substrings such as limit and unsupported. Resource, denied
  capability, and unsupported-feature failures must propagate. Confirm that
  language option changes restore the prior state on every exit. Test selected
  and unselected failing branches, group independence, analytic cases,
  existing UDA results, and subsequent valid queries in the same session.
  Run the complete generated library and CLI suite and inventory.
  The scoped repair passed six focused V8-bridge/evaluator cases and
  then six focused actual generated Rust cases, including the pre-existing
  UDA and resource-error cases. Four new exports changed one root source
  file; 2,707 of 2,708 generated files were identical, and normal Cargo
  reused all 256 group builds. Only the changed root and host were compiled
  (32.35 seconds); the focused actual tests finished in 24.70 seconds.
  At this historical repair milestone the full updated generated library and CLI did not yet run. Later dedicated default and opt-in actual outcomes are recorded below.
  The narrow explicit value-error classification in this repair is not a
  general typed error model; preserve the resource/unsupported propagation
  regressions and extend the error categories independently.
- **Explicit private-release provider:** upstream candidate 3311802 adds an optional OpenDP
  dependency and provider boundary, but its historical integration job
  obtained a dependency lock during CI rather than committing the updated
  lock. Its generated suite had 219 successful tests, one failure and three
  ignored tests. Resolve the conditional aggregate regression first. Then
  verify the checked-in dependency lock, default and opt-in builds, refusal
  without an explicit provider, output width/types and resource limits,
  provider lifetime in retained prepared plans, and the documented one-shot
  adapter policy. The recovered provider source and fixed optional lock
  now pass same-manifest default-off and opt-in V8/reference-host focused
  tests (five and seven respectively), including actual experimental
  OpenDP library execution. The new four exports were subsequently
  compiled and linked in actual generated Rust; seven focused opt-in
  cases passed; five actual default-off cases passed on the same emitted
  root and lock. At that historical focused milestone the full generated acceptance suite and CLI were unverified. See the later dedicated actual default/opt-in receipts below; broader semantics and privacy assurance remain separate.
  An experimental provider adapter or a shape/type test is not a general
  privacy guarantee.

## Core compiler

Default generated Rust is portable, checked, and engine-free. An optional
native register-intrinsics feature has its own safety boundary. See
[architecture](architecture.md), [output](output.md), [metadata](metadata.md),
and the [proposal inventory](proposals.md).

| ID | Priority | State | Acceptance evidence / next action |
|---|---|---|---|
| C01 | P0 | VERIFIED | Load pinned binary Wasm modules; baseline core and upstream CI executed binary guests. |
| C02 | P0 | VERIFIED | WAT input and generated execution; baseline verify includes WAT recipe and integration fixtures. |
| C03 | P0 | INTEGRATED | Validate all input, including eliminated instructions. Fixed 317-script [run](https://github.com/mkusaka/igata/actions/runs/52777552571) had 59,960 calls and 6,218 negative cases. Thirteen separate new inputs passed; the whole 330-script manifest subsequently passed the [independent actual Hosted full-spec run](https://github.com/mkusaka/igata/actions/runs/52994322389) at a4e56308 with 60,160 invocations, 6,397 negatives, unsupported 0 (see [exact receipt](full-spec-hosted-evidence.json)). The bounded pinned corpus is verified. Later revisions and wider proposal/profile combinations are separate; queued or failed runs do not satisfy these expanded obligations. Maintain exact proposal/profile inventory and reject unsupported encodings. |
| C04 | P0 | VERIFIED | Emit executable Rust source rather than embedding an engine; baseline generated workload jobs pass. |
| C05 | P0 | VERIFIED | Generate a usable Cargo project; baseline core/large jobs build and execute generated projects. |
| C06 | P0 | VERIFIED | Typed Rust export surface on core fixtures; extend API coverage for additional proposal value types with C03. |
| C07 | P0 | VERIFIED | Host import interface and typed signatures on core fixtures; extend cross-module combinations with C03. |
| C08 | P0 | VERIFIED | Split large outputs and compile generated guests; baseline GoogleSQL and large guest jobs pass. |
| C09 | P0 | INTEGRATED | Bounded parallel generation; [actual fixed five input matrix](performance-data/generation-determinism/evidence.json): 25 full-module generations with automatic and explicit 1/4/9 workers; identical complete trees, no measured universal resource bound. Worker performance/runtime acceptance remains separate. |
| C10 | P0 | INTEGRATED | Stable file trees and deterministic failure order; [actual fixed five input matrix](performance-data/generation-determinism/evidence.json) confirms exact files/content/mode and 4 identical first validation failures with omitted invalid bodies and unchanged prior output. Historical Lua sweep gave 50 identical tree captures; extend across hosts, architectures and other inputs. |
| C11 | P1 | INTEGRATED | [Actual selected-export fixed5](performance-data/filtered-offsets/evidence.json): 24 selected original indices retained, 9,550 exact body mappings, 34 retained bodies; generated Rust bytes measured and 10 repeated complete filtered trees identical. Separate actual deduplicated alias fixture preserved two distinct original export indices and one emitted target, unknown entry failed with prior tree unchanged. Full reachability/indirect target proof and ordinary execution remain open. |
| C12 | P1 | INTEGRATED | [Actual five input matrix](performance-data/generation-determinism/evidence.json): all 20 in-place regenerations retain exact full-tree nanosecond mtimes. Incremental publication still validates/lowers/stages; actual incremental Cargo build time and incremental lowering not established. |
| C13 | P1 | DETAIL_DEFERRED | [Actual binary offset map](performance-data/filtered-offsets/evidence.json) has 9,550 exact original body ranges independently decoded from pinned Wasm, plus distinct alias ranges; full source-level debug mapping/reconstruction and CFG provenance remain open. |
| C14 | P1 | INTEGRATED | Multi-crate split, including 256-group GoogleSQL. [Current actual four-crate helper fixture](verification-evidence/shard-helpers-current.json) passed three ordinary native assertions with graph six local packages and exact pre/post source tree, 256 helper slots with correct deduplication/profile selection, and three source generation profile controls. Explicit 999 shards were capped to three validated bodies on a separate tiny generation case. Automatic sizing, root crate/rustc memory and packaging of the same sharded guest remain open. |
| C15 | P2 | INTEGRATED | [Actual current-source CLI fixture](native-cli-robustness-evidence.json) validates exact profiled calls and ranking, no overwrite, unknown function rejection and cold annotations. Hot-function profiles and LLVM PGO are distinct; matched performance/equivalence matrix is still open. |

## Guest isolation and capabilities

| ID | Priority | State | Acceptance evidence / next action |
|---|---|---|---|
| S01 | P0 | INTEGRATED | Separate instance memory and globals; [actual combined generated guest](combined-isolation-evidence.json) passed private memory64/shared memory32, fork and fresh-instance identity, mutable global and table isolation; host-imported memory alias combined evidence remains separate. |
| S02 | P0 | INTEGRATED | Checked accesses and traps; [actual combined mixed-width test](combined-isolation-evidence.json) preserves exact last-valid private memory word on OOB store, distinct private/shared buffers, typed null/table-OOB traps. Broader shared, bulk, GC and optimized combinations remain open. |
| S03 | P0 | INTEGRATED | Guest memory/table quotas and allocation checks; [actual combined fixture](combined-isolation-evidence.json) confirms initial allocation rejection, mixed-width aggregate page quota and table growth limits, exact failure sentinels. [Actual native shared threads fixture](native-threads-current-evidence.json) additionally passes mixed-width bulk copy, fork and per-instance shared growth quota. The [current source actual imported budget fixture](native-snapshot-budget-evidence.json) adds alias-reservation/release and competing host buffers in reverse index order (2/0), and 12 snapshot cases including aggregate private growth and imported backing growth constrained by live limits. Host process RSS and broader pressure/scheduler proof remain separate. |
| S04 | P0 | INTEGRATED | [Actual current-source resource fixture matrix](resource-boundary-evidence.json) compares 12,030 exact result/trap/remaining-fuel/partial-effect traces across profiled, default and four-crate split (36,090 records, identical). Broader profiles and host polling refinement remain open. |
| S05 | P0 | INTEGRATED | [Actual current-source resource fixture matrix](resource-boundary-evidence.json) includes call-depth/stack/fuel combination and the separate exact suspended-continuation aggregate stack/depth/allocation boundary fixture under panic=abort. Native scheduling/full cross-component pressure remains open. |
| S06 | P0 | INTEGRATED | [Actual current-source CLI and robustness fixture](native-cli-robustness-evidence.json) passed typed result/fuel/memory/table/ABI/cancellation traps and exact core scalar/wide direct/tail import cancellation and host error precedence; [continuation resource fixture](resource-boundary-evidence.json) passed under panic=abort. Other cross-boundary and abort-profile combinations remain open. |
| S07 | P0 | INTEGRATED | Default host rejection and capability policy; [actual combined fixture](combined-isolation-evidence.json) executes an explicit observer capability and rejects the same import when no host grants it. Broader adapter combinations remain open. [Six canonical unsupported Preview 1 ABI fixture](wasi-unsupported-abi-evidence.json) rejects each malformed return before guest initialization, valid ENOSYS with no new capability. |
| S08 | P0 | INTEGRATED | External cancellation, calls and waits; [actual combined fixture](combined-isolation-evidence.json) verifies shared fork/snapshot cancellation, preserved fuel and no cancelled external effect, fresh independence, resumption after explicit clear. [Actual current-source native threads fixture](native-threads-current-evidence.json) passed 4/0: FIFO pre-registered selection, wait mismatch/timeout, unaligned/OOB/private errors, cancellation/deadline waiter cleanup, explicit bounded thread spawn. Native scheduling refinement and broader external host interactions remain open. |
| S09 | P1 | INTEGRATED | [Actual current-source CLI fixture](native-cli-robustness-evidence.json) passes fuel exhaustion, deadline before initialization and hard watchdog reaping of an owned spinning guest with build directory cleanup. Embedding must separately bound its own host calls and OS process. |
| S10 | P1 | INTEGRATED | [Actual CLI fixture](native-cli-robustness-evidence.json) passes file/nested read-only directory snapshot, scratch-limit and symlink refusal; fixed-seed host robustness preserves the immutable mounted file across all admitted tested calls. No live host directory capability or general concurrent-tree guarantee. |
| S11 | P1 | DETAIL_DEFERRED | [Built-in Preview 1 default denial and typed socket ABI](wasi-socket-evidence.json): all four standard socket calls capability-denied for valid inputs with unchanged guest memory; malformed raw signatures rejected before initialization. Actual direct-host18/0 and CLI2/0, scoped Clippy/fmt passed. Broader explicit opt-in network capability policy remains open; no networking is granted. |
| S12 | P1 | INTEGRATED | [Actual CLI and robustness fixtures](native-cli-robustness-evidence.json) pass explicit input/env, output-limit errno, non-UTF8/NUL stdin, bounded file/output and descriptors over 17,920 fixed-seed calls to 35 host import names and 69 wrong arities. Broaden component combinations. |
| S13 | P1 | INTEGRATED | [Actual direct Preview 1 host](wasi-unsupported-abi-evidence.json) exercises deterministic injected clock/entropy and no ambient access; [fixed-seed host boundary suite](native-cli-robustness-evidence.json) uses explicit providers with quotas and immutable snapshots. General device/provider proof remains open. |
| S14 | P1 | INTEGRATED | Snapshots at export boundaries, restore limits and branching; [actual combined fixture](combined-isolation-evidence.json) restores private memory/global/table, preserves live fuel, shared memory and explicit external Arc effect (not rolled back). [Current native snapshot checks](native-snapshot-budget-evidence.json) passed all 12 including live deadline/request cancellation, atomic refusal on oversized memory/table/heap, imported memory growth, and non-Clone host consuming round trip. Full generated cross-component/large state and host effects remain distinct. |
| S15 | P2 | INTEGRATED | [Actual current-source snapshot tests](native-snapshot-budget-evidence.json) cover private copy only first mutation, empty access preserving shared checkpoint, consuming branch isolation and live shared memory; separate WASI clone coverage is in the direct host suite. The same exact native [rotated snapshot microbenchmark](native-snapshot-budget-evidence.json) completed 606 timed observations (101 each at 64KiB and 4MiB, three warmups per series): fork/clone/detach p50=1,282/30/1,282 ns and 103,606/30/103,486 ns, with pointer/byte invariants. This supports cheap checkpoint sharing versus first-write copy in this local harness; total retained RSS, larger guests and matched repeated acceptance remain separate. |
| W01 | P0 | INTEGRATED | Preview 1 virtual files, streams, arguments, environment and providers; [actual canonical unsupported-import ABI evidence](wasi-unsupported-abi-evidence.json): all six valid ENOSYS with no memory/host effect, all six malformed result declarations rejected before start, socket regression retained. Distinguish supported calls from complete WASI conformance. |
| W02 | P1 | INTEGRATED | [Actual current-source host and CLI](native-cli-robustness-evidence.json) exercise bounded file/directory mounts, untrusted guest boundary arguments and poll_oneoff; [actual direct host suite](wasi-unsupported-abi-evidence.json) covers readable streams/timers, aliased buffers and provider rejection. Wider async I/O and explicit capability matrix remain open. |
| W03 | P2 | INTEGRATED | Preview 2 component execution, resources and async fixtures; [Explicit insecure-seed candidate](verification-evidence/w03-seed-experiment/README.md) preserved default-denial and independent secure random provider and was independently [verified with a fresh exact wit compiler](verification-evidence/w03-seed-hosted-observation.json) at run 53019203959/job164167926638: actual compiler identity, four selected component tests out of 64 discovered (63 filtered each), unmodified generated ordinary guest across 5 configurations × 10 assertions (50/0), and existing wasm32-wasip2 command stdout/stderr/mount checks. The exact five-file candidate is adopted under this scoped gate. The independent [fresh two-child test-only gate](verification-evidence/w03-env-children-hosted-observation.json) passed two selected tests, 26 ordinary assertions and the expected alias-mutant rejection; the three exact test files are also adopted. Fresh full suite/CI and broader interface/compose coverage remain open; see the [26-interface source/evidence inventory](wasi-preview2-command-scope.md). |

Evidence and precise limitations: [runtime](runtime.md), [WASI](wasi.md),
[components](components.md), [threads](threads.md), [differential](differential.md).
The [current-source opt-in target tests](native-cli-robustness-evidence.json) additionally passed both previously ignored tests using installed wasm32-unknown-unknown and Node: multi-buffer standalone Rust WASI uppercase guest, and actual generated 32-bit Rust/Wasm table-handle checks in Node. No target download, native-architecture claim or new external capability.
No security guarantee or hard resource bound follows from a passing smoke test.

## Source-to-crate and maintenance

| ID | State | Acceptance evidence / next action |
|---|---|---|
| B01 | INTEGRATED | C scalar, pointer/opaque handles, strings, arrays and metadata, nullable/status mapping. [Actual generated ABI recipe](recipe-evidence/binding-abi-first-hosted.json) passed explicit C aggregate shim layout (size/alignment/offset), bounded string/byte buffers and nullable/RAII; actual automatic by-value aggregates and broader layouts remain open. |
| B02 | INTEGRATED | Explicit ownership/destructor and error policy. [Actual generated ABI and standalone C/C++](recipe-evidence/binding-abi-first-hosted.json) passed explicit guest/host callback slots, wrong signature and invalid-table traps, C shim RAII and live cross-instance memory identity/quotas. [Actual typed-slot migration](recipe-evidence/binding-abi-typed-local.json): source-built corrected compiler, AST 13/0, guest/host 2/0, three targeted compile failures, API and stale-lock rejection, reviewed package/lock and byte-identical noncallback add/handles. [Fresh actual Hosted replay](recipe-evidence/binding-abi-typed-hosted.json) on 896ff861 passed signed typed fixture 2/0, three compile-fail controls, identical locked package, plus standalone C/C++ memory aliases 1/0. Admitted i32 and i32-to-i32 slots are now distinct from GuestPtr; pointer-to-array compatibility retained. The [existing actual split-3 callback fixture](verification-evidence/table-callbacks-current.json) then passed with all original assertions, exact generated dependency graph of 5 local packages and no generated source changes, including legacy forwarded invokes, stale IDs/snapshot and definition quota. The [explicit wide-callback design](table-callbacks-explicit-design.md) now has an [unadopted isolated four-source candidate and projected actual evidence](verification-evidence/wide-callback-experiment/README.md): five native projection tests and ten valid WAT controls generated on the existing compiler. The scoped actual new compiler, single/split native guest, 10 rejection mappings, intentional arity mutant, complete library/runtime/C API and binding recipe regressions still require successful Hosted execution; no production implementation or adoption is claimed. General callback signatures, instance/lifetime identity, aggregate/native C++ ownership remain open. |
| R01 | INTEGRATED | Locked zlib, Lua, SQLite source-to-crate round trips; pinned tiny Cargo and custom command fixtures now have local source build, locked generated Rust tests (12 assertions each), and offline Cargo package verification on the exact fused-runtime compiler. Direct C/C++ and GNU Make pinned fixtures also have actual local build, locked Rust integration test and offline package verification (3 cases); see [recipe evidence](recipe-evidence/clang-make.json). Independent pinned CMake 3.31.6/Ninja 1.13.2/Meson 1.13.1 fixtures also pass actual local build, locked generated Rust tests (12 calls each) and offline package verification; official tool asset and package receipts recorded in [Stage 1 recipe evidence](recipe-evidence/cmake-ninja-meson.json). First [Autotools Hosted source build/locked generated Rust test/offline package](recipe-evidence/autotools-first-hosted.json) succeeded, actual first lock committed; a [fresh locked Hosted reproduction](recipe-evidence/autotools-locked-hosted.json) passed with identical complete package SHA and actual test. First [Bazel Hosted setup](recipe-evidence/bazel-first-hosted-failure.json) verified asset hashes but failed a version-only startup probe before build. Version probe corrected; [second Hosted failure](recipe-evidence/bazel-local-repository-failure.json) blocked embedded local repository initialization in nofetch mode. Bounded local bootstrap correction retained downloads disabled; [third Hosted attempt](recipe-evidence/bazel-copy-failure.json) reached successful Bazel target analysis/build during nofetch replay but failed the generated Wasm copy (permission denied) before Rust test/package. Atomic replacement of only the generated guest is prepared. [Fourth Bazel Hosted actual success](recipe-evidence/bazel-first-hosted.json) passes source build, locked nofetch test (12 actual exports) and offline package verification with exact output lock committed. [Fifth fresh committed-lock Hosted reproduction](recipe-evidence/bazel-locked-hosted.json) passed all three commands, actual test and verified nofetch replay, with identical whole crate SHA-256 and locked contents. All prescribed build-system classes have actual small fixture evidence (C/C++, Make, Cargo, custom, CMake, Ninja, Meson, Autotools, Bazel); general projects/versions, cross-platform reproducibility and broader supply-chain/update requirements remain open. |
| R02 | INTEGRATED | [Two fresh current-source locked WAT replays](recipe-evidence/wat-provenance-local.json) pass actual native GCD 8,192 calls, ordinary package verification with the complete identical 16-member archive, minimal CycloneDX subject/Wasm/API/recipe and generated Cargo lock/MIT notice identities, and wrong subject/modified SBOM/modified owned input rejection without prior output change. Full build image/toolchain and transitive inventory and actual signed GitHub attestation remain open; no attestation or publication was issued. |
| R03 | INTEGRATED | [Actual public drift check](recipe-evidence/upstream-drift-actual.json) identified four existing pins differing from upstream HEAD with both monitor and CLI, three offline monitor tests passed. [Reviewed owned fixture update](recipe-evidence/reviewed-api-update.json) detected exact added/changed/removed API, stale lock rejected and preserved, reviewed regenerated tree identical, actual test and package passed; a fresh independent replay reproduced complete crate SHA. [Recipe maintenance coverage](recipe-maintenance-coverage.md) distinguishes historical generated locks from present external recipe directories, recipe-owned versus upstream headers, cached generation versus fresh locked rebuild, and the Wasm-only attestation subject. Existing pinned external-source update/release and attestation workflow end-to-end remain open. No crate publication is implied. |
| O01 | INTEGRATED | Validated lowering, explicit control/value slots, local optimization and typed dispatch. Full optimizing SSA pipeline remains outside verified scope. |
| O02 | IN_PROGRESS | Repeated current full/filtered release generation baseline collected (50 rows); Lua memory and remaining targets require improvements, comparable runtime and rustc measurements still open. |
| T01 | INTEGRATED | Fixed official/extra suite and invalid inputs; differential tests compare state, traps, outputs, host calls, remaining fuel and allowed FP results. Preserve exact fixture counts, and reject false successes. |
| T02 | INTEGRATED | Directed and generated boundary cases; maintain property, fuzz and golden evidence across debug/release, all profiles and native architectures. |

See [build](build.md), [build monitor](build-monitor.md),
[provenance](provenance.md), [optimization audit](optimization-audit.md), and
[engineering record](progress.md). Generated package users should not need a
C compiler, engine, JIT, external service or build-time SDK. Source-build
tools and trusted recipe execution have a different trust boundary.

## Feature coverage

Use the pinned [proposal matrix](proposals.md) as the detailed inventory:
record revision, positive and negative cases, generated Rust compilation
and execution, differential evidence and supported combinations. No unassigned
draft opcodes may be invented; unsupported features need explicit rejection.
Maintain SIMD and relaxed SIMD, memory/table64, threads and atomics,
exceptions and tail calls, typed references and GC, continuations,
dynamic linking, component and async paths independently. The current
baseline covers selected combinations, not all possible combinations.

## Workloads

A recent exact-source CI run has a [verified job-level workload receipt](native-workload-ci-evidence.json) despite cancellation of the parent CI run. At 8b6ef134, the completed workloads job passed 21 generated Rust tests (selected CoreMark, large primitives, inflate, MicroPython, SQLite SQLLogic, QuickJS, GoogleSQL allocator, CPython Unicode, SpiderMonkey, Linux and llama smoke); its eleven script steps passed. Completed large Graphviz (1), CPython (3), inference (1) and source-build upstream (12) tests also passed, with exact named test cases and raw job log SHA-256 recorded. These are fresh scoped actual executions, not complete corpus conformance, full GoogleSQL large suite, DuckDB SQL, general SpiderMonkey/native targets or performance acceptance. The portability job's seven-triple cross-compilation step passed but its separate thumbv7em-none-eabi GC/continuation-only fixture failed E0599 (missing new UnhandledSuspension Trap stub), independently recorded. The same old stub was actually rejected locally by rustc on wasm32-unknown-unknown; the corrected storage-only fixture compiles on wasm32-unknown-unknown and host x86_64, with the subsequent exact thumb Hosted replay and seven-triple cross-check job completed successfully at 7f50da84 (run 52996591723/job 164092241501, raw log checked). No runtime implementation changed.

[Current exact W01 source CI](native-current-source-ci-evidence.json) at ce0b81a2, run 53006416003, completed seven of eight job checks successfully: workloads 21 actual tests (11 script steps; measurement skipped), upstream 12 actual tests, Graphviz 1, CPython 3, inference 1, binding ABI 2 plus standalone import-alias 1, and the complete seven-triple cross-check plus thumb core/alloc storage-only compile. The verify job failed specifically on Clippy bool literal comparison in the array-pointer binding test at line 1138; remaining full-test/profile/Preview2 checks were skipped. An [exact mapped test-only correction](recipe-evidence/binding-clippy-test-fix.json) reproduces that lint, passes corrected narrow Clippy and three mapped return spelling assertions, and passes rustfmt; the complete fresh verify job is still pending. No production behavior was changed.

The full GoogleSQL and large generated-engine checks are moved from the broad CI large matrix to the dedicated `large-sql-engine` workflow, retaining the same two check names, scripts, 150-minute standard runners, read-only checkout, pinned ordinary Rust and independent manual run grouping. This keeps proof- or docs-only changes from superseding those executions; relevant compiler, lock, shared workload or script changes still trigger them. The initial migration checks that both earlier actual jobs (53000936771; GoogleSQL 164106746596, engine 164106746003) ended before starting duplicate work. A failed/expired gate is a blocked execution, not a successful guest check. The public main branch protection metadata and applicable rules were read before migration (only deletion and non-fast-forward restrictions, no required check contexts); no ruleset was altered.

Build and run generated Rust from pinned upstream artifacts; track separate
upstream/engine results, exact selected test suite and deviations. The
baseline CI ran the scripts below; older evidence in linked documents is
not a new measurement.

| ID | Workload | State | Existing evidence / outstanding acceptance |
|---|---|---|---|
| E01 | CoreMark | INTEGRATED | [Recent actual workloads](native-workload-ci-evidence.json) minimal reference and full command/CRC checks passed; establish matched target performance. |
| E02 | zlib | INTEGRATED | [Recent actual workloads](native-workload-ci-evidence.json) repeated-match inflate and pinned source-build Adler32 vectors passed; full upstream coverage/exclusions open. |
| E03 | libpng | INTEGRATED | [Recent actual source build](native-workload-ci-evidence.json) indexed PNG filters/transparency comparison passed; broaden upstream fixtures. |
| E04 | Lua | INTEGRATED | [Recent actual upstream Lua scripts and source helper test](native-workload-ci-evidence.json) passed; full coverage/exclusions and performance/peak memory remain open. |
| E05 | SQLite | INTEGRATED | [Recent actual database and memory-only source recipe](native-workload-ci-evidence.json) SQLLogic/select1/error recovery and 4 typed generated API cases pass. Do not count SQLite as DuckDB. Full upstream acceptance remains open. |
| E06 | QuickJS | INTEGRATED | [Recent actual Javascript runtime](native-workload-ci-evidence.json) and value-tag tests pass; scripted runtime and isolated closure snapshot branches scoped, full upstream coverage and cold costs remain open. |
| E07 | Graphviz | INTEGRATED | [Recent actual large render_dot_graphs](native-workload-ci-evidence.json) plus selected primitive tests pass; broader upstream graph rendering and performance open. |
| E08 | CPython | INTEGRATED | [Recent actual large interpreter 3 tests](native-workload-ci-evidence.json) and Unicode primitive test pass; expand upstream modules and capabilities. |
| E09 | DuckDB | IN_PROGRESS | Official worker produces signed Int32 total=42; generated relocation matches 16 MiB on recorded revision. Combined linked-table reference capture passed: 27,184 guest-index and 277 GOT-labelled appended entries, direct invoke counts validated, official Arrow decoder 3 tests passed. Pinned constructor oracle and bounded host/slot replay harness prepared: small actual generated guest 8 passed, Node 8 passed, actual 256-group constructor source emission only. The initial scoped Hosted constructor job failed exit101 in the combined step; full raw log could not be retrieved, so specific cause remains unknown. The subsequent independent diagnostic [failed at final cc link](duckdb-diagnostics/large-link-failure.json) after 2,270.516s (Cargo101, one compiler/linker error, observed max child RSS15,014,748KiB); actual ld reason truncated, no OOM conclusion. New same-oracle explicit mold single-thread link/resource diagnostic and head/tail capture prepared, actual [small generated ctor host](duckdb-diagnostics/serial-mold-small-stage.json) linked with confirmed mold comment and eight tests passed; the later [staged giant observation](verification-evidence/duckdb-constructors-opt-s-localized-actual-failure.json) verified the fresh giant build/link and native launch but failed the original official oracle (child exit101, six tests passed, one failed). The first failure marker localizes the original constructor invocation assertion at `scripts/workloads/duckdb-constructors.rs:115`; the internal cause and actual/expected payload remain unknown. Both observed typed GOT callbacks and bounded connection host imports passed eight small actual generated guest tests; implicit/explicit official references matched every direct initial-table source type and typed appended callback signatures. Full generated constructor, open/connect/query/response/release/disconnect remain unverified. |
| E10 | GoogleSQL | INTEGRATED | Baseline and reconciled collation/threshold actual generated analyzer, library (277 pass, 4 ignored), and CLI tests pass on their recorded revisions. Six focused actual cases also pass after the conditional-aggregate repair; its full updated suite remains open. The isolated private-provider boundary and optional one-shot OpenDP host adapter passed five default-off and seven opt-in reference-analyzer/host tests on the same final manifest. The new generated Rust opt-in root/host compiled with all 256 groups Fresh, and seven focused actual opt-in tests passed. Actual default-off also passed five focused cases on the same root and lock. The [independently completed actual default-feature dedicated job](large-workloads-hosted-evidence.json) ran 280 library tests successfully (four ignored), two targeted timing cases, and the complete existing scripted CLI checks. The [separate actual full opt-in OpenDP workflow](googlesql-opendp-full-hosted-evidence.json) succeeded at cc461dcc, run 53005180013/job 164120947070, with 282 passing/0 failed/4 ignored library tests (1,040.50s), two actual timing checks each 1/0 and complete fail-closed script/CLI gates, Rust1.101.0/system OpenSSL3.5.5 and exact script/registry lock. It is distinct from the default actual suite; ignored tests, separately disabled parser timing checks and general privacy assurance remain unverified. Verify the combined current compiler and measure rustc peak; extend evaluator semantics against the same upstream analyzer. |
| E11 | SpiderMonkey | INTEGRATED | [Recent selected SpiderMonkey script step](native-workload-ci-evidence.json) passed, plus [verified dedicated actual large engine initialization/evaluation](engine-hosted-evidence.json) one passing test; full engine conformance remains open. |
| E12 | llama.cpp | INTEGRATED | [Recent actual large inference greedy decode](native-workload-ci-evidence.json) and llama script passed; bounded pinned inference only, no general performance/model claim. |
| E13 | Linux | INTEGRATED | [Recent actual source-build Linux RV32 boot-to-shell and pthreads](native-workload-ci-evidence.json) and Linux script passed; bounded experiment, not universal kernel/device compatibility. |

The latest targeted large-code-model DuckDB attempt confirmed the small
relocation fixture but failed at the giant executable's link: [exact
Hosted failure receipt](duckdb-large-model-hosted-failure.json), run
52998958051/job 164100040020. The remaining signed 32-bit PC-relative
relocations originate in precompiled standard sysroot core/compiler_builtins
sections (observed displacement envelope about -2.51 GB, outside signed
32-bit range), rather than previously diagnosed generated GOTPCREL.
OOM/oom_kill deltas were zero. No giant executable ran, so constructors
and SQL remain unverified. A [separate representative generated-shard optimization/ELF-size preflight](duckdb-shard-preflight-plan.md) registers opt0/1/s, exactly group0/group240/largest distinct and support closure, actual ELF size/relocations/time/RSS and unchanged tiny eight-test oracle per profile. It never links the giant root. The [first representative attempt](verification-evidence/duckdb-shard-preflight-first-attempt.json) completed actual opt0 group0/240/23+support library compilation (31.421s, max child RSS1,167,336KiB), then failed the strict GNU readelf text section parser; opt1/s and tiny oracles were not reached, and exact rejected formatting row is unknown. The approved [binary ELF/readelf crosscheck correction](verification-evidence/duckdb-shard-elf-parser-correction.json) verified 14,030 indexes of four existing small-model/large-model actual archives against independent readelf and equal prior totals, plus 11 synthetic format/bounds/corruption negatives. One corrected representative-only retry registered at a8850b26 (run 53010036580) without changing input compiler source, opt settings or resource gates; the [actual corrected representative-only result](verification-evidence/duckdb-shard-preflight-corrected-hosted.json) passed all three opt0/1/s selected four-library builds and 24 unchanged tiny oracle tests. For the three sampled groups opt-s executable-text ratios 0.1456–0.1655 and allocated file-backed ratios 0.1366–0.1461 versus opt0 establish a meaningful sample margin only, not whole-giant displacement or execution. No giant executable is established. A [single new opt-s-only giant attempt](verification-evidence/duckdb-constructors-opt-s-preparation.json) is prepared from the exact representative source a8850b26 with the prior receipt as a hard prerequisite, locked actual native generated tiny eight-test oracle and the unchanged seven-test actual giant constructor oracle. One isolated std Hosted runner, build120min/total150min, job1, disk>=20GiB, MemAvailable>=4GiB, target<=16GiB, OOM and owned process-group guard, serial mold and large model unchanged. The exact isolated opt-s-only run 53012826988 is active; no terminal giant link or constructor result is established. Do not rerun the same giant link, change the default profile or suppress relocation overflow.

See [workloads](workloads.md), [large guests](large.md), [DuckDB](duckdb.md),
[SpiderMonkey](spidermonkey.md), [inference](llama.md), [Linux](linux.md).

## Platform execution

| Target | Priority | State | Acceptance |
|---|---|---|---|
| Linux x86_64 | P0 | VERIFIED | Baseline native CI and local generated execution. |
| Linux aarch64 | P0 | INTEGRATED | [Native ARM64 success](native-workload-ci-evidence.json) at 913ab5, actual aarch64/NEON toolchain, 45 library + 5 flex/SIMD + 3 companion + 1 generated component tests (54 pass; no failures). Current complete profile/workload and cross-platform matrix still open. |
| macOS aarch64 | P0 | INTEGRATED | [Native ARM64 success](native-workload-ci-evidence.json) at 913ab5, exact aarch64/NEON check and the same selected 54 passing library/SIMD/flex/component tests. Complete current feature combinations and workloads still open. |
| Windows x86_64 | P1 | INTEGRATED | [Actual current-source cross-check success](native-workload-ci-evidence.json) for compiler and generated vector crate with native-simd; not native execution. [Scoped actual native Windows workflow](verification-evidence/windows-native-preparation.json) ran three native attempts; [third exact diagnosis](verification-evidence/windows-native-third-diagnosis.json) has native identity and 21 passing independent cases, library failed at a test path spelling assertion. A test-only raw-component correction passed exact Linux 3/0; [Actual corrected native x64](verification-evidence/windows-native-corrected-hosted.json) run 53017796334/job164163198132 passed the exact focused path-shape regression and 67 selected library/flex/SIMD/snapshot/callback cases, all zero failures/ignores. Broader profile/workload matrix remains open. |
| Linux musl | P1 | INTEGRATED | Cross-check is distinct from native execution; [scoped native musl workflow](verification-evidence/linux-musl-preparation.json) prepared for actual target-native static ELF selected tests and an independently linked/executed exact generated callback guest. [Actual musl execution](verification-evidence/linux-musl-hosted.json), run 53013389782/job 164148498046, 67 passing selected tests (46 library, 5 flex, 3 SIMD, 12 snapshot, 1 callback) and an independently linked static generated callback guest exit0/graph5. [Fresh actual musl replay](verification-evidence/linux-musl-current-replay.json) run 53017796412/job164163198124 after the test-only path correction independently passed the same 67/0 and static callback graph5. General native workload/profile matrix remains open. |
| Windows aarch64 | P1 | INTEGRATED | Cross-check is distinct from native execution; [scoped native Windows ARM64 workflow](verification-evidence/windows-native-preparation.json) ran the same three native attempts; [third exact diagnosis](verification-evidence/windows-native-third-diagnosis.json) has 21 independent passing cases and matching library test failure. [Actual corrected ARM64](verification-evidence/windows-native-corrected-hosted.json) run 53017796334/job164163198171 passed the independently observed exact path shape and all 67 selected library/flex/SIMD/snapshot/callback cases with no failures/ignores. Broader profile/workload matrix remains open. |
| iOS aarch64 | P2 | INTEGRATED | Type checks do not establish device execution. |
| Android aarch64 | P2 | INTEGRATED | Type checks do not establish device execution. |
| no_std + alloc | P2 | DETAIL_DEFERRED | [Actual corrected storage-only fixture](native-workload-ci-evidence.json) compiles on wasm32-unknown-unknown and x86_64 after E0599 missing Trap stub failure was reproduced and repaired; actual embedded thumb target replay passed in the next Hosted job; whole generated guest currently uses std. |

## Performance acceptance

Measure equivalent work and equal safety settings with pinned inputs and
toolchains, repeated interleaving, comparable hardware and exact tree,
profile, worker count, and oracle. Record actual elapsed time, throughput,
peak RSS, generated Rust bytes, cold/warm rustc time and peak RSS,
LLVM pass time, final binary bytes, startup, instance latency, p50/p95/p99.
Filtered and complete-module generation are separate. Report skips and noise.

| ID | Metric | Initial | Long-term | Status |
|---|---|---:|---:|---|
| P01 | Runtime / native C | <= 3x | <= 1.5x | INTEGRATED: selected comparisons, workload acceptance open |
| P02 | Runtime / Wasmtime | <= 1.5x | <= 1x | INTEGRATED: selected comparisons, workload acceptance open |
| P03 | Small instance startup | <= 1 ms | <= 100 us | INTEGRATED: distributions exist; matched acceptance cohort open |
| P04 | Fuel overhead | <= 20% | <= 5% | INTEGRATED: compare same operations and polling behavior |
| P05 | Full-module generation throughput | >= 10 MB/s | >= 100 MB/s | IN_PROGRESS: repeated release full medians 5/5 initial, MicroPython minimum 8.69; long-term 0/5 |
| P06 | Generation peak RSS / Wasm | <= 20x | <= 5x | IN_PROGRESS: four of five initial, Lua median 22.86×, long-term 0/5 |
| P07 | Emitted Rust bytes / Wasm | <= 30x | <= 10x | IN_PROGRESS: all five repeated initial; long-term Graphviz/Lua only (2/5) |

A separate [completed reservation diagnostic](performance-data/b35701a0/reservation-hosted-plan/actual-success/README.md) passed 32 ordinary instrumented data runs/16 pairs and 4 separate smaps observations/2 pairs on one Hosted runner; 992/124 events and all exact source/tree gates passed, no excluded samples. Full append capacity fell 2,171,111 bytes per pair and retained peak capacity 394,430 bytes; median observed process peak changed only 11,472 to 11,294 KiB. This is an instrumented diagnostic, not acceptance of the normal reserve-exact candidate. The three earlier failed attempts remain recorded. Actual initial Lua and long-term P05-P07 acceptance remain unmet.

The independent [actual early-validator-release experiment](performance-data/early-validator-drop-hosted-plan/actual-result/README.md) completed all execution gates at 3442eb5b, run 53008844734: three genuine locked builds, 640 actual rows/320 pairs/80 complete trees/64 strict report groups, 31 ordinary focused tests plus four baseline witnesses and the exact generated wrong-value mutant [0] rejected by expected [1]. No excluded samples; every paired median time gate passed, with A/A deviations only 1/80 per seed. Nevertheless **both performance seeds reject the candidate**: Lua median RSS 21.7235x/21.9283x (>20, zero of eight passes each), SQLite full median speed 9.891843/9.884217 MB/s (<10, zero of eight passes each); initial medians 3/5 in both, long-term speed0/5 RSS0/5 size2/5. No early-drop source adopted. No direct cross-host comparison or weaker gate is inferred.


At e9989aed, full-module single observations in MB/s were MicroPython 9.99,
QuickJS 7.65, Graphviz 10.14, SQLite 8.36, Lua 8.88. Lua peak RSS was
27.59x Wasm. All five generated Rust byte ratios were below 30x.
These historical observations do not establish current performance or
repeatability. The older CI paired steps were skipped. A new local pinned
release baseline at b35701a0, in five rounds with alternating filtered/full
order, records 50 validated actual observations. Full-module throughput
medians are 12.99/13.31/15.84/12.48/13.61 MB/s (MicroPython, QuickJS,
Graphviz, SQLite, Lua). Peak RSS ratios 13.58/15.14/10.21/14.84/22.86 and
Rust byte ratios 11.15/10.81/9.51/11.46/9.49. The fixed input and binary
hashes, exact source tree and raw report checksums are in
[the benchmark receipt](performance-data/b35701a0/README.md). Only initial
throughput medians, not every trial, reach the initial goal; Lua peak
memory and long-term throughput/RSS fail. No cross-environment causal
comparison, runtime, startup, fuel overhead or generated-Cargo execution
claim follows from this generation-only baseline.

The follow-up Lua worker diagnostic on the same binary/input recorded 50
paired full-module observations with identical complete path/content tree
hash. Explicit 1/2/3/4/5 worker median throughput was 6.17/9.10/10.80/
12.06/13.23 MB/s, median RSS ratios 16.61/17.19/18.30/19.23/19.53.
Four explicit workers balanced observed throughput and memory: all five
throughputs exceeded 10 MB/s, but the maximum RSS was still 20.01×.
Sampled process high water was associated with parallel lowering and is
not allocation-level attribution. A proposed automatic worker cap is
not an implemented or verified improvement. Compare all five fixed inputs
and output identity, retain explicit worker overrides, and remeasure
actual default behavior before accepting a change.

The all-five explicit-count simulation at 284c3e39 measured 50
more paired default/candidate rows with identical full output trees per
input. Counts 8/8/9/7/4 yielded full-module throughput medians
14.90/14.20/16.04/12.83/10.64 MB/s and RSS medians
12.63/13.51/10.07/13.90/19.17. Lua paired median RSS ratio was 0.820
and time ratio 1.285; worst Lua throughput 6.293 MB/s and RSS 20.014×,
so this simulation does not establish all-trial initial acceptance or
a general speedup. The Graphviz default-equivalent count also varied.
The simulation is evidence for selecting an experimental default policy,
not evidence that a changed compiler has been measured or accepted.

A separate actual experimental worker-cap compiler e73cb8d then ran
100 paired full/filtered observations (ten report-validator passes) and
sixteen exact complete tree comparisons. All five candidate full-module
medians met the initial throughput/RSS/source-size levels and every
candidate full RSS observation was within20×. Lua median RSS improved
23.031→18.951 and paired peak ratio0.825, with paired time ratio1.136
and median speed13.159→11.423 MB/s; the minimum 9.924 still misses
initial throughput. QuickJS filtered paired time ratio1.144 and noisy
other tails are retained. Full tree identity held across all10 default
and six explicit-worker combinations. See [the isolated actual candidate
receipts](performance-data/b35701a0/README.md#actual-experimental-automatic-worker-cap).
That source candidate is not yet adopted by this integration; focused
functional checks and the combined compiler comparison are separate
acceptance requirements. Long-term generation 100 MB/s and5× RSS remain
unmet. Subsequent worker-cap and independent batch-cap comparisons were withheld
after missed repeated RSS/paired-time gates; exact raw samples and rejected
source patches are preserved in the benchmark receipt directory. The
[normal finished-string compaction candidate](performance-data/b35701a0/compaction-normal/)
was also rejected despite actual selected tests 33/0, 640 timed input/scope rows,
320 paired comparisons and 32 complete matched output trees. Both prespecified
same-source seeds missed Lua RSS: candidate full medians 22.074× and 22.287×
and zero of eight within20× in each seed. The separate instrumented
capacity reduction does not establish formal benchmark acceptance. No
candidate production source was adopted. See
[performance](performance.md#full-module-generation) and
[output storage](output.md#peak-memory-on-the-pinned-lua-module).

## Formal verification acceptance

Formal proof is an additional first-class requirement with the same
priority as executed regression tests, not a replacement for them. Separate the independent Wasm specification,
compiler lowering/optimization preservation, and actual emitted Rust
verification. A proof about a separately hand-written example cannot
establish equivalence of the generated artifact.

| ID | State | Acceptance evidence / next action |
|---|---|---|
| F01 | PARTIAL | [Independent initial Wasm specification](../verification/wasm_semantics.md) defines typed stack/locals, control targets, store, return, trap and a separate checkpoint model. Verus proves the chain source theorem, initial branch/arithmetic/metering lemmas, full/narrow integer load/store (1/2/4/8-byte widths, little-endian and sign/zero extension), memory32/64 nonwrapping effective-address bounds, OOB whole-store preservation and typed mutable global assignment; admitted raw integer transitions, select and bit counts, and an exact source conditional branch fixture. Latest independent proof 161 verified/0, all 61 intended negative source postconditions rejected in 12 files; adds admitted validated-CFG structured control (`nop`, local.tee, explicit return, unreachable, br_table) and non-atomic `memory.copy`/`memory.fill` with exact mixed-width bounds, overlapped copy snapshot and whole-store trap. Alias resolution, concurrent/shared access, full CFG construction and other Wasm operations remain. |
| F02 | PARTIAL | Initial independent source-chain/identity and metering lemmas verified. The mapping from actual compiler rule selection, CFG extraction and optimized lowering to these lemmas is not yet proved. Include transitions, branches, traps and state; record theorem revision, exact assumptions and verifier result. |
| F03 | PARTIAL | The [chain proof runner](formal-verification.md#first-executable-cut-the-optimizer-chain) verifies the exact generated leaf body and dispatcher body bound by digests to the selected Wasm input. Dispatcher verification uses a separately proved no-interruption Runtime model, not the native Runtime implementation. General operation/CFG-derived annotation, loops and native refinement remain open. |
| F04 | PARTIAL | In the [downstream chain proof-sidecar cut](../verification/downstream_chain_initial_evidence.json), Verus reverified and exported 105 producer obligations, a distinct consumer imported only the verified `.vir`/`.rlib` and proved two calls (1 verified, 0 errors), and false fuel and frame claims failed at precise postcondition/precondition obligations. Tampered metadata and ordinary source copies were rejected before import. Ordinary Cargo passed 30 result/fuel checks, exact generated sources unchanged, with only the ordinary guest dependency. Native `Instance` API refinement, general proof reuse and proof for other artifacts remain open. |
| F05 | PARTIAL | Initial source-spec proof and actual emitted-body chain overlay both have positive verification. The initial overlay verified 18 obligations; the hardened overlay with the extended source model verified 35 under no-cheating. Changing only emitted value or fuel body in the proof copy produced one expected postcondition error each, not a build error. Extend from this narrow shape to branches, memories and loops; no timeout, unsupported construct or native runtime boundary is counted as proved. |
| F06 | IN_PROGRESS | Inventory Verus features and use every applicable capability; inventory verus-tla and other extensions, Loom and Kani, then build missing Igata-specific verification extensions when needed. Record justified exclusions. Overlapping proof or bounded-check coverage is welcome; distinguish each model, its assumptions and its scope. |
| F07 | READY | Maintain a proof coverage matrix and reusable theorem/artifact ledger alongside the test suite. A successful test, verifier invocation without proof, skipped proof or bounded check outside its established scope never satisfies an unproved equivalence obligation. |

Use separate proof states READY, IN_PROGRESS, PARTIAL, UNSUPPORTED,
TIMEOUT, ASSUMPTION_DEPENDENT, BLOCKED, and VERIFIED. Only discharged
obligations with justified assumptions count as VERIFIED. Record compiler
proof and each generated-artifact proof separately, with property, input
Wasm digest, exact emitted Rust digest, compiler and independent-spec
revisions, verifier version, positive proof result, negative-obligation
result, explicit assumptions/trusted boundary, timeout, and local or CI
receipt. The capability inventory records tool/version, feature,
applicability with reasons, bounds/scope, evidence, and status.
Test ordinary/proof-enabled builds for equal runtime behavior, ordinary
output and dependency boundary, and no added runtime instructions,
allocation or cost from proof code.

An initial chain emission observation on the earlier compiler at 5035e86
found the actual generated leaf truncates its input to i32 and copies the
result slot. Its body is preceded by a nine-fuel checkpoint and followed
by a one-fuel return checkpoint. Wasm's ordinary semantics and the
Igata-specific checkpoint resource contract must be defined separately;
the runtime cancellation/deadline/fuel wrapper still needs its own
refinement proof. The first independent semantic proof has now run; current emitted-artifact and actual runtime refinement proofs remain unverified.

The initial independent proof slice at 6b2e7c was checked with Verus
0.2026.12.27.fb52791, commit fb5279106582f89d3b3124a4650f55c31780443c,
Rust 1.100.1 and matching bundled Vstd/SMT. The positive command
`verus --crate-type lib --num-threads 1 --multiple-errors 10 verification/wasm_semantics.rs`
returned exit 0 with 14 verified and zero errors. The explicit negative
control `verus --crate-type lib --num-threads 1 verification/wasm_semantics_negative.rs`
returned exit 1 with 14 verified and one error, the expected false result
postcondition. Only proof-only files changed. This initial TCB comprises
the verifier, solver, Vstd and agreed semantics, with no new assume or
external-body assertions. The result is a partial independent source
proof, not actual emitted Rust equivalence or a proof of all transformations.

The second independent source slice at ef2a6d extends the same model
with full-width i32 little-endian loads and stores, mathematical effective
addresses for memory32 and memory64, all-store preservation on bounds
failure, preservation of other distinct identities on writes, and typed
global access and mutability. The positive verifier run returned exit 0
with 23 verified and zero errors. The old chain negative returned exit 1
with 23 verified and one expected postcondition error; the three new
wrong-endian, wrapping-address and immutable-write postconditions were
all rejected (24 verified, 3 errors, exit 1). These are independent
source-semantics obligations, not proofs of the emitted load/store
implementation. Module alias resolution, shared/atomic interactions,
memory growth, actual allocation/host behavior and remaining instructions
are unproved.

The third independent source slice at 79e98157 adds raw i32 binary
semantics for the admitted operators, division trap and the exact
conditional branch fixture, plus general typed condition-pop and
target transfer in an already validated CFG. The positive suite returned
31 verified and zero errors. Three negative files rejected seven intended
false postconditions (one chain result, three store errors, three control
errors). These are still independent semantics obligations, not the
compiler's derivation of and preservation of every CFG.

The initial emitted-chain runner at c60543a bound the exact actual Wasm
input, emitted part, function bodies, compiler and independent model SHA-256
digests in [the evidence record](../verification/chain_initial_evidence.json).
The actual generated leaf and dispatcher bodies are preserved byte for byte
in the positive proof overlay. Verus reported 18 verified, 0 errors, exit 0.
The wrong-value and wrong-fuel variants each reported 17 verified and
one expected postcondition error, exit 1. The separate ordinary Cargo
consumer using the real generated Runtime passed 30 result and fuel cases;
the emitted part and manifest remained unchanged. The dispatcher proof is
under its verified **no-interruption model**. Native Runtime::tick,
host/cancel/deadline refinement, general compiler correctness and all
other emitted artifacts are still unproved. Rerun this cut on changes to its independent semantics, executable body
or verifier inputs. The hardened runner at c1446d8 was rerun with the
third independent model (digest recorded in
[the no-cheating evidence](../verification/chain_no_cheating_evidence.json)):
35 verified, zero errors, exit 0 under `--no-cheating`. Both actual
proof-copy mutants each returned exactly one expected postcondition
error (34 verified, exit 1). The real normal Cargo consumer again passed
30 cases with unchanged emitted-part and manifest digests. The model and
native Runtime refinement boundary remain unchanged; later proof or
compiler input revisions require another check.

The four actual emitted i32 add, multiply, and, and rotate-left artifacts
at 87b4a64 use the third independent model and recorded exact input,
compiler, generated body and proof-prefix digests in
[the operation evidence](../verification/i32_initial_evidence.json).
Verus `--no-cheating` returned 35 positive obligations for add/multiply
and 36 for and/rotate-left (zero errors in each run). Each operation's
wrong-value and wrong-fuel negative copy rejected exactly its intended
postcondition (eight total). The ordinary Cargo consumers passed 252
return/fuel cases per operation (1,008 total), with unchanged emitted
part and manifest digests. The runtime model still excludes interruption;
compiler-wide lowering, native Runtime refinement, and generic proof
derivation are open. This evidence predates the following spec revision.

The fourth independent slice at ebe44878 proves the exact countdown
source loop for every u32 input and arbitrary unchanged store by
induction on the decreasing remainder. A separate proof step bound is
not Igata fuel. Verus `--no-cheating` returned 40 verified and zero errors;
four negative files rejected nine intended postconditions, with no other
errors. This is a source semantics theorem. Actual emitted countdown,
branch, memory and generic lowering obligations remain unproved; rerun
the artifact suite against the new independent specification before
claiming combined evidence.

The emitted structured branch at 768f868 uses the fourth source model
and carries exact body, erased ghost loop invariant, emitted native
Runtime and dispatcher hashes in
[the control evidence](../verification/control_initial_evidence.json).
The positive branch proof and the exact native checked-subtraction fuel
tail reported 45 verified, zero errors, exit 0 under `--no-cheating`.
Wrong branch/value and wrong fuel copies each had exactly one intended
postcondition error (44 verified, exit 1). The separate ordinary Cargo
consumer passed 55 result/fuel cases with unchanged emitted part,
Runtime and manifest digests. The polling/cancel/deadline prefix of actual
Runtime::tick and its refinement remain unproved; deterministic fuel
tail evidence does not establish native interruption behavior. Generic
CFG extraction, emitted loop and memory obligations remain open.

The fifth independent slice at 64adc507 proves selected i32 reduction
contracts from the actual `src/lower/expressions.rs` rule inventory:
for literal identity/constant and equal-input rules with their explicit
preconditions, independent source value/typed trap is preserved for all
inputs. With original instruction cost retained, the model preserves
fuel and cancellation/deadline outcomes. Actual `reduce` selection,
constant-folding correctness, operand identity across slot versions and
effect boundaries remain distinct F02 proof obligations. Verus
`--no-cheating` returned 54 verified and zero errors; five negative
files rejected thirteen intended false postconditions. The older actual
artifacts were not rerun with this fifth model in this revision.

The sixth independent slice at fe8d4465 expands source numeric i32
semantics with signed/unsigned division and remainder, separate
zero-denominator and signed MIN/-1 overflow traps (signed remainder in
that case is zero), truncation toward zero, bitwise operations, masked
shifts and rotates. Verus `--no-cheating` returned 69 verified, zero
errors; the six new false contracts and thirteen earlier negative
contracts all rejected their intended postconditions. Normal Cargo and
existing independent API are unchanged. Actual lowering and emitted
artifact obligations for these additional operations remain open.

The seventh source slice at c8e8d231 extends the independent 64-bit
integer semantics to fifteen binary operations, full-width signed and
unsigned division and remainder with distinct traps, six-bit masked
shifts and rotations, and preservation of the arbitrary source store.
Verus `--no-cheating` returned 86 verified, zero errors, exit 0, and all
twenty-seven negative postconditions (eight new) were rejected as
intended. These are source theorems, not evidence of a general selector
or actual emitted i64 verification. Normal Cargo remains unchanged.

The isolated Loom 0.7.3 model at 863da0d extracts the actual
`Shared::notify` source method byte-for-byte against the recorded
`src/threads.rs` digest. Its independently pinned Cargo lock and source
hashes appear in [the Loom evidence](../verification/loom/evidence.json).
The three-thread modeled pre-registered-waiter/address/count cases and
intentionally wrong-count control returned three successful test cases
(two positive, one expected exact panic). The exploration permits up to
1,000 branches per permutation without a separate time/permutation or
preemption cutoff. This is a modeled synchronization result, not a
proof of the full native wait registration/timer/cancellation or C11
behavior. The separate proof package is not a root Cargo dependency.
Kani and temporal-logic tooling/application remain separate gates.
The upstream Verus-TLA library pin ff97d67 (0.1.2 source) independently
verified 145 obligations with zero errors under the same pinned Verus
and `--no-cheating`, preserving all eight exact upstream blob identities
and source SHA-256s. See [the upstream receipt](../verification/tla/upstream_initial_evidence.json).
The upstream result alone verifies the logical library's own obligations.
The separate actual-mapped abstract worker protocol at dd89754a on the
exact pinned `worker.in` and `runtime.rs` bytes then verified 153
obligations (145 upstream plus 8 Igata) under the same Verus
`--no-cheating`. Six false temporal properties each rejected their
intended postcondition (153 verified, six errors, exit 1): cancellation
priority, fuel on canceled tick, notification/publication order,
duplicate publication, consuming before publication, and unconditional
notification progress. See [the protocol receipt](../verification/tla/worker_initial_evidence.json).
The conditional pending-notification progress theorem requires explicit
weak fairness and enabled transition, while the negative control shows
progress without fairness cannot be inferred. This is an abstract
worker safety/liveness cut, not native lock/thread/waker scheduling,
actual runtime refinement, host progress or shared atomic wait/notify.
Those separate obligations remain open; no ordinary Cargo dependency
is added. The source-exact `Reply` projected fragments at 7351d129 add
two executable publication/consumption refinement proofs conditionally
on the abstract phase/token correspondence: exact `state.result =
Some(value); state.waker.take()` and wait/poll `state.result.take()`.
Verus returned 155 verified, zero errors (145 upstream, 8 worker, 2
projected fragments); three actual fragment mutations each rejected the
intended projection postcondition (154 verified, one error). `Option::replace`,
native mutex/Arc/waker ownership, caller state, and temporal native
refinement remain unproved. The fused i32 runtime source revision
b4c91aa was reviewed and revalidated under both temporal runners:
worker 153/0 plus six exact rejections, Reply 155/0 plus three exact
rejections; the worker source, actual mapped tick/cancel fragments and
model/overlay identities are unchanged. Preserve the historical receipts
and separately select the new exact runtime-source receipts
[worker](../verification/tla/worker_runtime_b4c91aa_evidence.json) and
[Reply](../verification/tla/worker_reply_runtime_b4c91aa_evidence.json).

The exact emitted fuel-batched countdown at 9c0d0df inserts
proof-only outer decreasing-state and inner iterator invariants that
erase to the actual generated body. The pinned fourth independent
specification and exact emitted source/deterministic metering hashes
are in [the countdown evidence](../verification/countdown_initial_evidence.json).
Verus `--no-cheating` returned 46 verified, zero errors; wrong counter
and wrong batched fuel copies each rejected their intended invariant
(45 verified, one error). For all u32 inputs the no-interruption success
contract consumes exactly `12*n+9` units of fuel, and the source result
and modeled memory/globals match. The failure proof establishes its trap
and the residual-fuel bound/nonincrease but not exact failed residual
fuel or partial scratch state. The ordinary generated consumer passed
273 result/fuel cases with unchanged emitted hashes (including batch
boundary cases and measured failure residues). This test set is not a
proof of those remaining failure fields. Native polling refinement,
compiler-wide loop correctness and reruns with newer models remain open.

The eighth independent source slice at fdd913df covers signed and
unsigned comparisons, eqz and integer width conversion/sign extension,
including i64 comparison results of type i32 and arbitrary typed frame
and store preservation. The original countdown theorem is kept with an
inductive step decomposition to fit the default proof resource limit.
Verus `--no-cheating` returned 96 verified and no errors; all thirty-five
negative postconditions (eight new) rejected as intended. These source
proofs do not certify corresponding actual emitted code or general
lowering; older artifact evidence remains pinned to its recorded spec.

The ninth independent source slice at dc9a02f proves exact Wasm i32
memory and mutable-global roundtrip fixtures for arbitrary valid store
inputs: little-endian bytes, out-of-bounds trap with entire store
unchanged, correct target update and unrelated memory/global state
preservation. It rejects invalid type and mutability assumptions.
Verus `--no-cheating` returned 101 verified, zero errors; all thirty-nine
negative controls (four new) rejected their intended postconditions.
These are source theorems. Actual emitted memory/global proof, alias
resolution, general compiler selection and remaining memory operations
must still be checked separately.

The isolated bounded Kani runner at e1556b7 extracts the actual emitted
chain leaf/dispatcher and deterministic metering tail, fixes official
Kani 0.69.0 package/bundle versions and hashes, and prepares two symbolic
positive cases with four covers and two intentional negative controls
at unwind bound eight. The ordinary generated wiring case and both
expected failing ordinary variants, synthetic result-classification
controls, and workflow static checks passed locally. Kani itself has
not been executed locally; the dedicated GitHub-hosted `formal-kani`
check is configured but its solver result remains unverified. Its
workflow/ref concurrency group is independent of DuckDB and other
workflows. This preparation is not a Kani proof and does not expand
verified formal coverage until intended bounded checks actually pass.
The [first Hosted Kani run](https://github.com/mkusaka/igata/actions/runs/52978955924/job/164033100656)
completed compiler generation and pinned setup, but the first leaf
model check failed a builtin memcmp unwinding assertion at bound 8:
one failed and 101 undetermined checks. This was rejected, not a proof.
At 7e7f764 the same array equality requirements are expressed as exact
scalar comparisons with explicit unwind 32, preserving the ordinary
source, safety and all unwinding assertions; the ordinary positive and
intentional failures and synthetic result gate passed. The corrected
[Hosted Kani run 52979634611](https://github.com/mkusaka/igata/actions/runs/52979634611/job/164035347502)
completed successfully at e50aa9eb. The exact chain leaf discharged 99
properties and the dispatcher 223, with four required dispatcher covers;
wrong value and wrong fuel each produced exactly one intended failure.
See [the verified chain receipt](../verification/kani_chain_hosted_evidence.json).
The original unwinding failure remains separate. These are bounded
source-derived model checks, not arbitrary compiler or Runtime polling
proofs.

The exact same-slot predicate at d57835f extracts the real `Value` enum
and `reduce` match statement from the compiler source. The ordinary
Rust wiring test passes 1,296 finite cases with three deliberate
predicate mutations rejected at the intended assertion (exit 101). The
separate Kani candidate admits all six value shapes, arbitrary index
and raw values, five reachability covers and unwind bound 8. Text
payloads are empty because the predicate never inspects them. The same
standalone workflow now prepares and executes both bounded candidates,
recording each independently; a chain proof failure does not suppress
the optimizer run when setup succeeds. The same corrected Hosted run also discharged the exact same-slot
candidate: 154 positive properties, all five covers, and three separate
mutated predicates with exactly their intended single failure (154,
154 and 166 properties respectively, five covers each). The artifact
18335698200 and [same-slot receipt](../verification/kani/optimizer_same_slot_hosted_evidence.json)
preserve the tested revision and results. This is the exact bounded
predicate check, not value equality across slot versions, effect
barriers, or complete native lowering. A later source/helper revision
needs its own run.

The actual emitted global set/get dispatcher at f0a542f uses the ninth
source specification (exact digest in
[the global artifact evidence](../verification/global_initial_evidence.json)),
the unchanged executable body with erased ghost annotations, and the
native deterministic fuel tail. Verus `--no-cheating` returned 106
verified and zero errors. The wrong-global and wrong-fuel copies each
rejected exactly their intended loop invariant (105 verified, one error).
The no-polling model proves a partial-state boundary: fuel below 3
leaves the store intact, fuel equal to 3 commits the global update then
traps at the return checkpoint, and fuel at least 4 yields exact result
and remaining fuel. Other globals, modeled memory and high slots remain
unchanged. The ordinary actual consumer passed 36 return/state/trap/fuel
cases. Native export/execute wiring and polling refinement, other
artifacts and compiler-wide correctness remain unproved.

The actual optimizer `safe_divisor` guard at 4cb2efb2 extracts the
unchanged executable predicate from `src/lower/expressions.rs` into the
Verus overlay. Source, body and independent model hashes are recorded in
[the selector evidence](../verification/optimizer_selector_initial_evidence.json).
For all eight literal i32/i64 division/remainder tags, a true guard
entails every raw left operand has a source successful outcome, and a
false guard entails a zero-divisor or signed-overflow witness. Under
`--no-cheating`, the positive suite returned 105 verified, zero errors;
five exact source-body mutations each rejected their intended
postcondition (104 verified, one error). This proves the narrow actual
literal guard rather than merely an independent reduction contract.
Actual `reduce` rule selection, tag/operand extraction, slot-version
identity, effect barriers, full constant folder and complete native
lowering remain open. The compiler source and normal Cargo are unchanged.

The actual comparison fragment at b04f4f09 mechanically extracts the
operator tag offset, Boolean same-value predicate and literal-left mirror
lookup from the real `reduce` source. With the independent source model,
all twenty i32/i64 comparison operations satisfy the mirror relation for
arbitrary raw operands, and the same-value predicate for semantically
equal operands. Verus returned 105 verified, zero errors under
`--no-cheating`; three actual Boolean/table mutations each rejected the
intended postcondition (104 verified, one error). The actual outer
`u64::from(bool)` conversion has not been proven with the pinned verifier;
actual tag provenance, slot-version/value identity and effect-barrier
obligations remain open. See [the comparison receipt](../verification/optimizer_comparison_initial_evidence.json).
This proof is a separate Verus cut; earlier Kani success is on its own
recorded e50aa9eb revision, not this changed helper revision.

The actual generated native `effective_address` and `checked_window`
helper bodies at 6c4368a are extracted without executable change; erased
closure annotations recover the exact Rust bodies. For arbitrary valid
Rust slice length (within `usize::MAX`), u64 address/offset, and length,
Verus proves checked non-wrapping address, checked borrowed window,
prophetic final borrowed span and preservation of all unrelated bytes.
[The exact helper receipt](../verification/memory_helpers_initial_evidence.json)
records 2 verified, zero errors, and two deliberate actual-body
mutants (wrong address subtraction and wrong window length), each one
expected rejection. The pinned verifier's separate feature probe cannot
justify the native `load_from`/`store_to` byte conversion and first-chunk
operations; seven unsupported diagnostics are not proof. The actual
emitted whole-memory dispatcher, native load/store and complete runtime
refinement remain open.

The tenth independent source slice at 0cc325c9 adds i32/i64 `clz`,
`ctz` and `popcnt` by bounded recursively scanned bits, their zero cases
and typed unary raw transition, plus scalar i32/i64 `select` for all
condition words, equal value types and arbitrary preserved store.
Verus `--no-cheating` returned 116 verified, zero errors; all forty-four
source negative postconditions (five new) rejected as intended. The old
countdown negative hides an already-defined expression to stay within
the verifier resource limit without changing the false postcondition or
assuming its result. Actual emitted bitcount/select, narrow/full memory
width contracts and generic lowering remain open.

A dedicated [formal-verus workflow](../.github/workflows/formal-verus.yml)
now registers all current source proof/negative files, actual artifact
and optimizer/helper proof cuts, the upstream temporal library and
abstract worker proof. It uses the exact pinned official Verus zip and
isolated Rust1.100.1 environment, a distinct workflow/ref group, and
separate stable ordinary Cargo artifact-consumer checks. Negative
source diagnostics must identify the exact intended postconditions;
timeouts, missing or unregistered cases and failures are rejected while
other independent checks continue. The strict parser passed three
synthetic controls and an actual source negative (previous model101/1;
not a proof of the current entire suite). The existing exact memory
helper artifact also passed 21 ordinary byte/window/roundtrip cases with
unchanged generated hashes; see the [ordinary receipt](../verification/memory_helpers_ordinary_initial_evidence.json).
This adds a reproducible combined Hosted gate, not a new successful
whole-suite run. The first exact Hosted solver and ordinary results at
this revision must be recorded separately from local slice histories.

A separate exact Kani memory preparation at 0878304 extracts the emitted
native address/window/load/store helpers, dispatch and deterministic
fuel tail. Both the current generic-word artifact and the local proposed
specialized-word variant passed their ordinary finite wiring probes
(160 cases each); deliberate wrong-store and wrong-fuel variants failed
the expected assertion. The bounded Kani model has eight memory bytes,
typed u32 address/value, symbolic u64 fuel, four reachability covers,
explicit unwind 64 and no external polling/real link/execute refinement.
[The preparation receipt](../verification/kani/memory_initial_preparation.json)
is not an actual Kani model check. The existing Kani workflow now runs
this third isolated check independently after setup; the old generic
source remains the current main until a distinct candidate passes its
ordinary, proof and performance acceptance. The [initial memory Kani
step](https://github.com/mkusaka/igata/actions/runs/52983395049/job/164047823846)
failed to compile because the standalone older-edition harness lacked
`std::convert::TryFrom`; chain and optimizer checks passed separately.
Artifact 18336069296 records this compile failure, not a memory proof.
The f6d6dfc harness-only import preserves exact native bodies and now
passes ordinary Rust2015 and 2024 finite wiring for both variants (four
160-case successes and eight expected negative exits101). The corrected actual
[generic-word memory Kani job](https://github.com/mkusaka/igata/actions/runs/52984024281/job/164049933180)
subsequently discharged the 509 positive properties and all four covers;
wrong-store and wrong-fuel variants each rejected exactly the intended
outcome assertion with exit 1 and the four covers. This bounded model
check used the *previous generic* emitted part/runtime, not the new
specialized fused path. See [the actual generic receipt](../verification/kani_memory_generic_hosted_evidence.json).
Artifact 18336798443 preserves the checked logs. The new specialized
candidate requires its own actual Kani discharge.

The narrow fused i32 native memory source at b4c91aa changes only
fused-window i32.load/i32.store lowering to checked u32 helpers; generic
load/store arms and other widths remain unchanged. For the actual
specialized emitted roundtrip dispatcher, exact six native helper
bodies and deterministic tick tail, Verus returned 117 verified, zero
errors and two intended actual store/fuel mutations rejected (116
verified, one error each). The proof establishes the modeled typed ABI,
whole memory/global observations, bounds, trap and fuel for this cut,
not native polling/link/execute or all lowering/widths. Its source,
compiler, exact f0 and helper identities are recorded in
[the memory proof receipt](../verification/memory_initial_evidence.json).
The ordinary actual generated consumer passed 384 typed state/value/trap/
fuel cases, and the selected existing regressions (41) and Clippy passed.
The broadened generic candidate was rejected after a 1.217 plain-store
paired time ratio; its evidence is kept. The accepted narrowed slice
has all six measured dispatchers and the memory roundtrip f0 raw
optimized assembly byte-identical to the baseline, with four alternating
release-process rounds all six paired median ratios between 0.985 and
0.9998. See [accepted performance evidence](../verification/memory_perf_final_evidence.json)
and [rejected candidate evidence](../verification/memory_perf_rejected_candidate.json).
The specialized ordinary Kani wiring passed and the [actual specialized Kani Hosted job](https://github.com/mkusaka/igata/actions/runs/52985050505/job/164053376284) on main `913ab5a6` subsequently completed successfully. Its exact specialized memory/dispatcher receipt records 408 properties and all four covers, with each deliberate wrong store/fuel variant rejecting solely the expected outcome assertion (exit 1). See [specialized bounded evidence](../verification/kani_memory_specialized_hosted_evidence.json); this is distinct from the older generic-memory 509-property receipt, with the same small eight-byte memory and unwind64 scope. Native polling, link and execute wrappers, arbitrary memory sizes and the general compiler remain unproved. This source change updates the current
compiler; older successful proof, CI and measurement revisions are not
current combined evidence. The latest registered Verus suite includes the
new exact memory dispatcher and ordinary consumer and both worker/Reply
cuts, selects temporal receipts by exact source, mapped fragments and
model/overlay hashes, and fails if no tracked receipt matches. The first
[Dedicated Hosted Verus job](https://github.com/mkusaka/igata/actions/runs/52982032045/job/164043331795)
completed with a failing aggregate proof-suite step. Raw job logs showed
expected process exits for the independent model, ten negative commands,
each then-registered artifact/temporal runner and six ordinary consumer
commands, but the aggregate failure must not be counted as a suite pass.
Artifact 18337263460 was listed; the exact aggregate JSON was not available
for local inspection. The source review found a deterministic receipt
schema mismatch: the two actual optimizer predicate runners report the
pinned version under `verus_version`, while emitted-guest runners use
`verifier_version`. The updated gate requires the correct field for each
known runner and matches the same pinned version and proof Rust toolchain;
it also reports per-case rejection reasons. This fixes the identified
schema defect, not proven to be the only cause of the previous aggregate
failure. The latest registered combined run with the new source is required;
no proof is accepted merely from a successful process or compiler exit.

The [downstream chain sidecar receipt](../verification/downstream_chain_initial_evidence.json) also demonstrated independently imported contracts, distinct proof and ordinary dependency graphs, verified producer/export and consumer, two precise proof rejections and two provenance tamper rejections. Only the explicit generated chain cut under its admitted Runtime model is verified; native `Instance` export/refinement remains open. The combined Hosted registry includes this additional cut and ordinary dependency check; keep the local result separate from the next Hosted run.

The [expanded independent integer memory source receipt](../verification/wasm_integer_memory_evidence.json) passed Verus with 144 verified and zero errors; the full current 11 negative source files rejected all 51 intended false postconditions, zero unrelated failures. This adds 22 generic full/narrow integer memory obligations and six exact countdown-composition proof obligations without changing its source theorem. During development, imported countdown expansion reached a verifier resource limit; those attempts were not accepted. Factoring the same step relation into short composition lemmas and locally limiting irrelevant unfolding in negative controls resolved the issue without relaxing postconditions, increasing the bound or adding assumptions. The Hosted registry now requires at least 144 source and 51 negative obligations with the exact diagnostic gate. Actual emitted artifact proof (including native old generic and new specialized memory) and downstream metadata checked on earlier explicit independent-spec hashes remain distinct receipts; the latest combined registry run must reverify them against the updated semantics. Shared/atomic alias resolution, float/SIMD, bulk memory, host/native runtime and general lowering remain open.

A separate [pending optimizer proof cut](../verification/optimizer_pending_initial_evidence.json) verifies ordered flush against a snapshot under explicit pure-term dependency and destination-order premises (9 verified, 0 errors, four intentional false postconditions rejected). Its actual [projected `Expressions::take` fragment receipt](../verification/optimizer_take_initial_evidence.json) checks the whole exact extracted method against an explicitly tokenized `Value`/`Vec` model (1 verified, 0 errors; all three intentional incorrect-body variants rejected). The Hosted registry independently requires both cuts and does not let the smaller pending source model satisfy the Wasm source count. Actual `emit` and caller invariant establishment, concrete dependency/effect/slot versions, native formatting/payload state and whole optimizer preservation remain open.

The [actual i64 proof receipt](../verification/i64_initial_evidence.json) reverified and exported the current 144-obligation source model and checked 11 actual emitted arithmetic/bitwise/shift dispatchers, 62 successful producer/dispatcher obligations in total (excluding the source export), 22 exact wrong-value/fuel mutation rejections, and 4,224 ordinary value/fuel/state cases. Precise compiler, input, runtime, dispatcher and metadata hashes are recorded. This is the admitted nontrapping i64 slice under the modeled host boundary, not proof of trapping division/remainder, all native runtime/poll/link/execute, or whole lowering; the current Hosted registry adds the i64 actual and ordinary pair.

The [pending prefix extension](../verification/optimizer_pending_prefix_evidence.json) now has 17 independent obligations and seven deliberately incorrect properties rejected (the earlier 9/4 receipt remains historical). The [actual take bridge receipt](../verification/optimizer_take_bridge_initial_evidence.json) invokes the exact projected executable method, derives the sound prefix, returned descriptor, height and read-disjointness from admitted suffix/term correspondence, and verifies 19 obligations including the independent model and exact method; each of three deliberate actual body mutations rejects one obligation. Opaque token decoding, actual `emit` caller validity, effects and native formatting remain explicit prerequisites not proved here. The pending independent Hosted gate requires 17/7 and registers the separate actual bridge.

The [actual projected emit append](../verification/optimizer_emit_push_initial_evidence.json) also verifies three exactly extracted executable `pending.push` statements for admitted i32/i64 constant and narrow local.get fragments, preserving projected suffix soundness/dependencies (28 verified, 0 errors including the earlier pending/take cut, three intended mutant-body rejections). Caller opcode/width dispatch, actual effect/flush ordering, operation accounting and native term formatting remain open; no broad compiler proof follows. The dedicated registry adds this independent actual fragment.

The separate [exact projected optimizer flush preparation](../verification/kani/optimizer_flush_initial_preparation.json) contains 918 finite ordinary wiring cases and four precise rejected mutations. Pinned Verus did not support the native `Vec::drain` primitive; no replacement theorem or assumption is counted as proof of that body. The dedicated Kani workflow now executes each admitted original/mutated flush harness and requires five coverage witnesses. Actual Hosted Kani execution is not yet established. The bounded pending/destination/token model does not establish native rendering, caller bounds or general compiler effects. Also, the take-bridge and emit-append runners were actually reverified with minimum positive counts (19 and 28) and exact negative relative count/diagnostic checks so adding unrelated verified model lemmas cannot spuriously invalidate an otherwise identical cut; no proof count minimum or rejection gate was relaxed.

The [actual unsigned division/remainder receipt](../verification/division_initial_evidence.json) checks all four i32/i64 fixed-op native projections and exact generated dispatchers against the previously verified 144-obligation independent source model. Each actual operator discharges six obligations (24 total) and rejects three deliberately wrong value/trap/fuel proof functions (12 exact rejections); all four overlapping-selector controls reject before verification. Ordinary same-artifact execution checked 3,456 boundary result/state/fuel cases including 360 actual divide-by-zero/remainder traps. The pinned historical compiler and exact runtime/part hashes are recorded; current Hosted registration re-verifies on the latest source. The initial signed division/remainder attempts failed or were unsupported and are retained as historical failures. General native binary helper, polling, host/link and arbitrary lowering remain open.

The [expanded independent structured control and bulk memory proof](../verification/wasm_control_bulk_evidence.json) checks 17 additional obligations (161 total, zero errors). All 61 intentional negative postconditions in 12 source files re-rejected with no unrelated errors, including 10 new controls. Admitted typed CFG stack/suffix transfer, explicit return/unreachable and non-atomic fill/copy include zero length, non-wrapping bounds, overlapping snapshot semantics, mixed memory address widths and whole-store trapping preservation. Source-model assumptions about validated labels, resolved memory identities and no concurrent writes are explicit; actual module resolution, compiler lowering, generated runtime, resource/fuel, data segments, calls, tables and atomics are not discharged. Separate actual-artifact and independent pending gates remain. The Hosted independent source gate now requires at least 161 positive and 61 exact negative obligations; earlier receipts remain historical and are not combined-current proof.

The first [Hosted flush attempt](https://github.com/mkusaka/igata/actions/runs/52988122016/job/164063608573) completed ordinary wiring preparation but the runner shut down during symbolic checking (exit143, no flush solver result or flushed proof artifact). Do not infer a counterexample or proof. Other Kani steps succeeded separately. The [split preparation](../verification/kani/optimizer_flush_split_preparation.json) preserves the original 16-entry candidate bytes, unwind20 and five covers; the distinct 4-entry projection adds partial-only scope. Actual ordinary controls passed 918 and 90 respectively, all four mutations per bound rejected, and five synthetic receipt controls passed. The dedicated workflow now runs each bound in an independent job separate from chain/memory with no fail-fast between bounds. Individual expected-case outcomes/log digests are persisted immediately and aggregate success requires all five exact rechecked receipts for that bound; interruption or missing receipt remains unverified. Actual model checking is pending.

The separate [actual signed division receipt](../verification/division_signed_initial_evidence.json) subsequently discharged the i32/i64 signed division proof (16 obligations per operator including precise `IntegerOverflow` vs `IntegerDivisionByZero` and fuel/partially committed scratch boundaries; eight targeted value/trap/overflow/fuel mutations rejected). This uses the pinned vstd checked-div contract with separately proved mathematical signed quotient/cast boundaries, not a newly assumed native contract. Ordinary generated consumers passed 1,728 cases, including 192 arithmetic traps and 12 signed overflows. The six-operator actual division registry now runs both unsigned and signed division and their ordinary consumers; earlier 144-obligation source pin and current 161-obligation source model require distinct receipts. Native signed remainder (`wrapping_rem`) remains unsupported in pinned Verus and is being independently investigated with bounded Kani, while native polling/link/host and general lowering remain unproved.

The [independent distinguished-waiter TLA projection](../verification/tla/wait_protocol_initial_evidence.json) verifies 163 obligations (145 exact upstream, 18 application) with 13 exact intended false properties rejected in two distinct negative files. Resolved-address FIFO rank/prefix and sampled notification count, cancellation/deadline/timeout/ready ordering, cleanup and conditional ready-to-return weak fairness are distinct from a joint native scheduler/mutex/C11/refinement theorem. The exact `Shared::notify` source agrees with the historical bounded Loom receipt; this is not a Loom rerun. The registered temporal gate verifies source/model/wrapper hashes and positive/negative counts independently from worker/Reply.

The [independent memory-state extension](../verification/wasm_memory_state_evidence.json) verifies 179 obligations including the unchanged 161 base source theorems (18 additional), and rejects all 17 new named false postconditions (8 and 9) in two independent negative files; the base 61 historical negatives remain separate. Source `memory.init`, data.drop, typed size/grow, zero-filled expansion, declared and architectural limits, no wrap and state preservation under failed growth/trap are covered only for resolved source identities and admitted non-shared model. Actual allocation, linking, compiler/runtime refinement, full custom-page proposal combinations, host/shared behavior and metering remain open. The Hosted registry treats the memory-state source extension separately from the base and pending gates, not additive duplicate coverage.

The [distinct signed-remainder Kani preparation](../verification/kani/signed_rem_initial_preparation.json) preserves the exact fixed-op projected native `wrapping_rem`/dispatcher and deterministic tick semantics with the deliberately bounded i8+boundary operands, arbitrary high i32 bits/fuel and small state. Local ordinary 2,916 finite cases across both Rust editions, 16 intended mutant rejections and five synthetic receipt checks are preparation only. The separate i32/i64 Hosted matrix checks five covers and all exact positive/negative outcomes, persistently recording each strict case receipt and timeout/incomplete status. The actual [i32 and i64 signed-remainder Hosted proof receipts](../verification/kani_signed_rem_hosted_evidence.json) are now verified for the bounded model: run 52992335212, each positive 292 properties and all five covers, eight targeted mutants total rejected at only the intended assertion, with all covers again. These exact emitted artifact and native runtime projection hashes match the reviewed source; the deliberately bounded operand domain, four-byte state and deterministic tick tail exclude full signed range, native host polling, linking and general compiler lowering. Pinned Verus still does not support the native remainder primitive.

The [second flush split Hosted attempt receipt](../verification/kani/optimizer_flush_split_hosted_attempts.json) shows both bound4 and bound16 runner shutdown exit143 before a solver outcome or mutated cases, while chain succeeded separately. Unchanged-condition repeats are suspended: the flush matrix is triggered by an exact relevant changed source/runner/template/parser push or explicit manual `run_flush=true`. A skipped flush is blocked/unverified, not whole Kani success; future fixed n cuts will be complementary, never replace either bound.

The [combined actual comparison/conversion proof receipt](../verification/compare_convert_initial_evidence.json) maps 30 exports/indices to exact emitted dispatchers in a single generated guest (20 typed integer comparisons and ten eqz/width conversions), checks all 225 actual obligations plus 60 precisely rejected value/fuel mutations; historical independent 144-obligation export and actual native tick/part hashes are preserved. The same ordinary generated artifact ran 31,680 result/fuel/state cases with just the real guest and consumer in its Cargo graph; no proof dependency. The current Hosted registry adds this cut and ordinary consumer; these fixed exported fixtures do not establish arbitrary Wasm decoding/attachment, all native host/polling or compiler-wide lowering.

The [independent typed guest call and tail-return source extension](../verification/wasm_call_semantics_evidence.json) verifies 206 obligations including the unchanged 179 memory-state composition (27 new); all 16 new false postconditions rejected at their intended locations in two separate files. Typed direct/tail activation and continuation, exact argument/zero-local and multi-result stack layout, retained prefix and shared store on return or trap, conditional tail versus direct-return layout and an exact short setter trace are covered in the resolved, validated integer source model. The registry requires both new negative groups and the independent 206 minimum, separate from the base 161/61 and memory-state 179/17 gates. Native ABI/host/reference/indirect calls, actual lowering or optimization selection and general module validation remain unproved.

The [independent nullable table and indirect-call source projection](../verification/wasm_indirect_calls_evidence.json) discharges 228 obligations including the unchanged 206 call composition (22 additional) and all 17 new exact false postconditions in two negative files. Unsigned table32/64 bounds, nullable resolved function identity, integer signatures rather than arity, distinct traps and typed direct/tail transfer are covered for the admitted source; the traced indirect caller covers all u32 selectors. Full table mutations, actual lowerer/callsite and native ABI, mixed GC/subtype/reference stack and host behavior remain unproved. Hosted registration requires independent 228/8/9 minima.

The [arbitrary admitted typed scalar attachment receipt](../verification/typed_scalar_initial_evidence.json) records independent Wasm decoding, automatically attached contracts to real emitted code with arbitrary export names/order, four exports mapping to three exact deduplicated dispatchers, 36 positive obligations (26 unique), eight exact rejected mutations and four independent mapping controls. An unsupported extra instruction is rejected before generation/verifier entry; prepare-only never counts as verified. Same generated Cargo consumer passed 3,264 actual value/fuel/state cases with only the guest and consumer packages. The supported decoder is deliberately limited to direct exported one-op integer comparison/conversion modules and rejects unadmitted input; general proof generation, arbitrary Wasm control/heap, host and complete compiler correctness remain open.

The [independent nullable table-state projection](../verification/wasm_table_state_evidence.json) verifies 252 source obligations including the unchanged 228 indirect composition (24 additional), with 20 exact false postconditions rejected in two separate files; each negative file has one additional checked fixture-validity lemma. It covers nullable funcref/get/set/size/grow/fill/copy/init/elem.drop, typed 32/64-width and mixed-width bounds, overlap snapshots, no partial state damage on trap/failure, function identity and a conditional set-to-indirect-lookup bridge. Actual compiler and native table allocation/mutation, shared state, full reference activation and subtype/GC/host semantics remain open. Registry independently checks 252 source obligations and at least ten intended negatives in each of two files without double-counting earlier compositions.

The [parameterized raw branch constants source model](../verification/wasm_branch_constants_evidence.json) verifies 164 obligations including the unchanged 161 core (three additional), with four exact false postconditions rejected. All i32 conditions and two arbitrary i32 constants are admitted in a precise validated CFG pattern, with unchanged store; this does not prove arbitrary CFG decoding, emitted compiler dispatch, or fuel. The distinct 164/4 registry does not re-count the source core.

The [reusable typed-scalar sidecar](../verification/typed_scalar_sidecar_evidence.json) verifies source-free proof consumption of the selected exact emitted WideLow dispatcher, producer export five positive obligations, downstream proof one positive and three exact wrong value/fuel/frame postcondition rejections, four changed identity/artifact/input rejections before proof import. The ordinary Cargo consumer of the same emitted artifact executes 32 two-call cases (64 native calls) with only guest and consumer dependencies. Both proof and normal consumer of the sidecar are new distinct Hosted gates based on the registered actual typed-scalar result, not on prepare-only data. Native Instance::invoke refinement, all admitted/other exports and general compiler proof remain open. The ordinary crate contains no verification dependency.

The [independent integer atomic sequential linearization source projection](../verification/wasm_atomic_semantics_evidence.json) verifies 275 obligations including the unchanged 252 table-state composition (23 additional), with 20 exact false postconditions rejected in two files (state negatives include five additional positive witnesses). It covers 1/2/4/8-byte load/store/RMW/CAS word results, masking and modulo arithmetic, natural alignment versus OOB traps, memory32/64 effective address checks, whole-state preservation on failed compare-and-swap, and two serial same-address fetch-add observations. This is only a sequential source linearization model, not native sequential consistency/interleaving/locking, actual emitter or batch selection, or native scheduling and wait semantics. Registry requires 275 and ten intended negatives in each source group.

The [actual admitted mixed CFG attachment](../verification/typed_control_initial_evidence.json) independently decodes one arbitrary-name binary containing signed constants −1/INT_MIN in branch Pick and a canonical countdown RepeatUntilZero. Source export 164/0, actual branch five and countdown six positive obligations, four exact wrong value/fuel mutations, three mapping mutations rejected and unsupported wrong-depth input rejected before compiler/verifier. The same generated module passes 328 ordinary value/fuel/state cases. Registered demo/ordinary are distinct from generic arbitrary Wasm control; failing countdown exact fuel/frame/scratch progress, native polls and general CFG/lowering remain open.

The [actual strengthened countdown failure certificate](../verification/countdown_failure_initial_evidence.json) reuses the byte-identical arbitrary-name RepeatUntilZero dispatch and independent source exports, proving seven obligations including exact insufficient-fuel remainder and completed progress for every admitted u32 input, no-interruption modeled fuel tail and retained frame. Two deliberate wrong remaining/progress claims rejected at their exact intended obligations (one failing proof each). Final x2 partial scratch and native polling/runtime refinement remain unproved. The registered dependent gate binds the exact typed-control proof and same 328-case ordinary consumer artifact; no duplicate ordinary test counts are claimed.

No formal proof coverage follows from regression or benchmark results.
Expand the actual artifact and compiler mapping obligations incrementally. At completion, all in-scope formal
obligations must be discharged (or an explicitly approved scope revision
recorded), in addition to the existing test, workload and performance gates.

## Latest combined adaptive scheduling measurement

The separate post-fused-runtime [adaptive experiment receipt](performance-data/b35701a0/adaptive-combined/metadata.json) contains 100 measured rows and 16 byte-identical full-tree comparisons, but the adaptive source was not integrated. Though all five full median initial speed/RSS/size targets and all 25 observed RSS samples met the initial limits, full paired time ratios were 1.172–1.465, with widespread slowdown and throughput minima below target. The same worker count Graphviz control also slowed, so no causal conclusion is asserted. The subsequent [balanced adjacent same-binary A/A and A/B control](performance-data/b35701a0/adaptive-control/metadata.json) recorded 320 measured rows, 160 adjacent pairs, 20 warmups and 32 strict report validator sets without excluding slow samples. A/A timings varied substantially (52/80 outside ±5%; ratios 0.413–3.230), and candidate Lua full median RSS was 20.530× with just 1/8 samples at or below 20×, paired time ratio 1.229; MPY/SQLite ratios additionally exceeded 1.05. The same candidate also passed 31 focused release tests. It is explicitly **not adopted**: report both favorable and unfavorable measurements, preserve broad timings and observed variance, then investigate a narrower independent worker-count/batch-retention experiment with a newly pinned baseline and clean measurement window. The baseline compiler and behavior remain unchanged by this receipt.

The next [B1 independent batch-live-cap experiment](performance-data/b35701a0/batch-b1/metadata.json), using the exact post-WASI compiler baseline, kept legacy worker count and limited the small auto batch retention independently. All 320 recorded timing rows/160 adjacent pairs, strict report validation and 16 full output-tree comparisons passed their measurement gates. Candidate Lua full RSS median was 20.192× (only 2/8 ≤20×), paired time 1.150, filtered 1.230; MPY full ratio 1.068, with noisy A/A controls (57/80 outside ±5%). Neither initial memory nor proposed performance-regression gates are met, so source is not integrated. Keep B1 results and investigate B2 (same live cap, five-worker hypothesis) separately, without claiming causal impact or relaxing long-term targets. Focused exact-source release regressions subsequently passed all 32 selected tests (partition3, output5 including late invalid body after capped batch, runtime22, actual CLI2) and the baseline/candidate generation trees remained measured separately. They do not overturn the performance nonadoption decision.

B2 [same-live-cap five-worker experiment](performance-data/b35701a0/batch-b2/metadata.json) recorded 352 samples with 176 adjacent pairs (including direct B1/B2 Lua pairs) and all 16 equal output trees, all 40 full RSS samples ≤20 and all initial medians met in this particular run. Lua full paired time median 1.136 still missed the predefined 1.10 candidate gate, and A/A variability was substantial. The B2 exact selected 32 release tests passed, but the candidate is not adopted. The [independent same-binary B2 repeat](performance-data/b35701a0/batch-b2-repeat/metadata.json) recorded all 352 rows, 176 pairs and 16 identical full trees: Lua full median RSS20.282× (just 1/8 ≤20), paired time ratio1.149 (all 8 slower), so the earlier favorable RSS result was not reproduced and the candidate remains rejected. Other scopes and the direct B1/B2 comparisons are preserved with no slow exclusions. Phase-level diagnostics on a separate instrumented build are next; diagnostic counts/timings must not substitute for official performance gates. No arbitrary cap adjustment or longer-term threshold change.

## Roadmap gates

The [engineering roadmap](roadmap.md) contains phases 0-12. Baseline and
native comparisons (0), control (1), state (2), sandbox (3), WASI (4),
performance (5), scale (6), recipe (7), bindings (8), proposals (9), large
guests (10), maintenance (11), high-end guests (12) must be supported
by the rows above rather than inferred from a phase label or CI status.

Paired generation measurements now admit explicit `filtered-first` and
`full-first` ordering without changing the default (6d1723f). Synthetic
controls check both orders, unchanged intended entry/filter arguments,
invalid/empty cases and failure short-circuit; shell syntax and output
validator passed. This is measurement infrastructure only. No new actual
release-mode performance or paired throughput/RSS/output-size results
have been collected, so numerical target and regression gates remain open.

## Integration evidence

| Revision | Requirements | Local / recorded checks | Hosted CI | Next |
|---|---|---|---|---|
| b0f955fe | Baseline | Prior fixed corpus, differential traces and workload examples | [9 jobs passed](https://github.com/mkusaka/igata/actions/runs/52858362528); paired measurements skipped | Compare exact current tree, phase 0 reconciliation |
| f6849762 | C03, C06, S01, E09 | Tested identical local tree: fmt, clippy with components/all targets, 5 normal dylink + 1 Clang integration test passed | [CI](https://github.com/mkusaka/igata/actions/runs/52965857675) queued at check | Complete DuckDB loader/SQL, shared feature combinations |
| 1c14edfe (source tested at f02f40a) | C03, S05-S06, W03 | fmt, Clippy with wit/all targets; generated component 3, continuations 2, core_link 4, spec harness 2 passed | [CI](https://github.com/mkusaka/igata/actions/runs/52966335308) pending at check | Additional 13: ten isolated runs passed, three failed |
| 00c42dab (manifest tested at 5927712) | C03, T01 | 10 additional pinned scripts individually passed; manifest requires 327, >=60,095 calls, >=6,369 negative cases | [CI](https://github.com/mkusaka/igata/actions/runs/52967117780) queued at check | Fix remaining failed fixtures |
| 37b6a46 (local follow-up) | C03, T01 | shared-i31 expected assertion supported; 65 invocations, zero negative and unsupported, passed | Expanded full run not yet confirmed | New manifest 328, >=60,160 calls, >=6,369 negative; remaining tests tracked below |
| fb198f9 (local shared draft verification) | C03, T01 | shared-globals fixed with profile-specific rejection of non-shared initializer references; 26 negative cases, zero invocations/unsupported, passed | Expanded full run not yet confirmed | New manifest 329, >=60,160 calls, >=6,395 negative; shared-builtins repaired in the follow-up |
| 93bfdeb (local tested source) | C03, S06, W03, T01 | Remaining shared-builtins historical profile fixture passed (2 negative cases); modern bounded component agents, fmt, Clippy wit all-targets and full C/C++ standalone archive with typed trap names passed | Expanded full run not yet confirmed | New manifest 330, >=60,160 calls and >=6,397 negative cases; run full expanded cohort |
| 1b8ec12 (local tested SQL source) | E10, O01, T01 | Rust 1.101.0 Linux x86-64; generated 256 shards, root compiler and library, 277 passed, 0 failed, 4 ignored, full CLI assertions passed, script exit 0 | Integrated SQL files identical; combined compiler full run not yet confirmed | Conditional/deferred aggregation and opt-in provider remain separate |
| c1f32cd (actual reference source) | E09, C07 | Pinned DuckDB official combined capture exit 0; table 42,171 to 69,632; 27,184 guest identities, 277 GOT-labelled, zero ambiguous/unknown; 5 small Node tests, standalone Arrow decoder 3 tests passed | Generated Rust constructor and SQL still not verified | Restore the actual table, then run initializer and bounded SQL/lifecycle |
| 616802e (local DuckDB constructor fixture) | E09, C07 | Official worker constructor capture exit 0 (4.337 s, 485,624 KiB peak RSS), 16 MiB before/after, 7,371 changed bytes, 287 bindings unchanged; 501 direct invoke calls all initial slots, 43 observed other host calls; Node 8 and small actual generated host 8 passed; actual large source emitted 378,968,890 bytes in 30.974 s, no Cargo; full harness type-checked against small split guest | Scoped constructor job configured, actual generated DuckDB constructor run not yet confirmed | Real constructors, typed GOT callbacks, open/connect/query/Arrow lifecycle, full generation proof and performance remain open |
| 0dcc701 (constructor diagnostic) | E09, C07 | Initial [constructor job](https://github.com/mkusaka/igata/actions/runs/52976716608/job/164025663921) failed exit101 in combined step, inspect passed; public elapsed33m46s, raw log unavailable. Separate stage runner actual small generated fixture 8 passed; compile/link 2.28s and exact binary execution stage verified, 2 synthetic controls and workflow static lints pass | Same full constructor fixture/gates preserved, diagnostic rerun configured; large actual failure cause not established | Identify failed stage and error; repair intended semantics rather than treating Cargo exit or diagnostic setup as success |
| b276614 (SQL host partial) | E09, C07 | Small real generated typed callback/host probe 8 passed, fixture/signature negative controls passed. Official explicit in-memory OPEN capture exit 0 (4.779 s), same ctor memory and Arrow int32 total=42; 838,677 scalar/19,315 legalized initial-slot OPEN calls and 3 typed GOT calls checked; every observed initial source type matched for both reference cases | [Constructor job](https://github.com/mkusaka/igata/actions/runs/52976716608/job/164025663921) running at check; no actual translated OPEN or SQL yet | Run bounded actual generated lifecycle after constructor gate; preserve explicit refusal of other callbacks/exceptions |
| ad5d244 (privacy host source / c894e3e evidence) | E10, O01, T01 | Same manifest default-off 5 passed, opt-in 7 passed with pinned official Wasm/V8 analyzer and actual OpenDP 0.15.1/system OpenSSL; fixed lock 233 registry entries, 47 additions, original 186 unchanged; graph default OpenDP 0 and opt-in 2, locked offline checks and generated-local-package metadata resolution pass | New four exports: 651 bindings, 169,945,315 bytes, 8.903 s, 2,707/2,708 files and all 256 group/support sources identical; actual opt-in root+host compile/link 33.31 s and seven focused pass, 0 failed, 279 filtered (19.58 s; receipt 3108cdff). Default-off actual host-only build21.75s/five focused pass 0 fail/279 filtered 16.91s (same root/lock; receipt993f29ad). Full library/CLI and full current compiler still unverified | Retain narrow experimental trusted-provider and one-shot scope; no general SQL differential-privacy proof or production privacy-budget claim |
| 8fb1a9a (actual focused SQL source) | E10, O01, T01 | Same pinned input and compiler from earlier SQL run; regenerated four export roots, 256 group sources unchanged and Fresh; new root + host compiled 32.35 s, 6 focused generated Rust cases passed, 0 failed, 276 filtered (24.70 s) | Updated full generated library/CLI and combined compiler suite not run | Keep complete-suite acceptance open; private provider separate |

Before a row is VERIFIED, record revision, input, build/profile/environment,
test command, expected and actual result, and independent hosted CI status
when available. For a local-only verified slice, distinguish local tests
from queued/skipped hosted jobs. Never treat an unrelated run or thread
completion as acceptance. Final acceptance requires every accepted in-scope
requirement, platform and workload check, performance target and formal
verification obligation on agreed evidence with no unresolved blocker or deferred detail; any revised target
must be explicit.

### Superseding obsolete automatic CI runs

Automatic push and pull-request runs use a workflow/ref concurrency group
and cancel an older run within that group. Dispatches use their individual
run ID so a development push does not cancel an intentional measurement.
Different workflows and refs remain independent. The periodic recipe drift
monitor and attestation workflow are unchanged.

The six workflow changes passed local YAML structural comparison (all
non-concurrency values unchanged), jactionlint, ghalint, and offline zizmor.
Action pins did not change; an initial repeated pinact check received a
GitHub API rate-limit response. A later retry on identical workflow files
passed. ShellCheck and online zizmor auditing were not executed. Hosted cancellation is
not established by the local checks alone. After updating main,
[older CI 52966513247](https://github.com/mkusaka/igata/actions/runs/52966513247)
was confirmed canceled while [the succeeding CI 52967117780](https://github.com/mkusaka/igata/actions/runs/52967117780)
was queued, not canceled. Older runs created under the
previous group configuration may need separate cancellation; do not count
a canceled run as a successful test.



### Completed partitioned ordinary CI

At `5b46fb981948ccc70f4c977492e6a9b0cbb7ac8d6f757acfb82278f0c52d00b7`,
[ordinary CI run 53105301486](https://github.com/mkusaka/igata/actions/runs/53105301486)
completed successfully with all eleven jobs successful. The three parallel
45-minute verification jobs preserved all sixteen former acceptance commands,
with the original setup repeated and one explicit fresh default locked debug
compiler build before the post-spec commands. The full unchanged spec script
ran without a directory/prefix override; its full-scope and identity-recheck
steps succeeded. The exact job records are:

| Ordinary job | Provider job ID |
| --- | ---: |
| verify-core (ten core commands) | [164447041019](https://github.com/mkusaka/igata/actions/runs/53105301486/job/164447041019) |
| verify-spec (full unfiltered spec command) | [164447040880](https://github.com/mkusaka/igata/actions/runs/53105301486/job/164447040880) |
| verify-post (fresh debug compiler and five original post-spec commands) | [164447040896](https://github.com/mkusaka/igata/actions/runs/53105301486/job/164447040896) |
| verify (aggregate) | [164459063207](https://github.com/mkusaka/igata/actions/runs/53105301486/job/164459063207) |
| workloads | 164447040647 |
| upstream | 164447040946 |
| portability | 164447040899 |
| binding-abi | 164447040947 |
| large (inference) | 164447040808 |
| large (cpython) | 164447040909 |
| large (graphviz) | 164447040920 |

All three child identity-record and identity-recheck steps succeeded. The
aggregate's actual step 3 (all three job results and observed source/toolchain
identities) succeeded; only its conditional cancellation-rejection steps were
skipped, as expected for a non-canceled successful run. This is a bounded
observed identity check, not a proof of complete system/image identity. The
previous [CI run 53092779423](https://github.com/mkusaka/igata/actions/runs/53092779423)
and its one verify-only rerun (jobs 164408010207 and 164423607004) were both
canceled during the spec step after the preceding sixteen steps succeeded;
the five subsequent checks were skipped and the cause was not established.
The initial partition [run 53104482581](https://github.com/mkusaka/igata/actions/runs/53104482581)
at `50fbd066` failed before creating any jobs. The invalid cancellation
status-function placement was corrected in the workflow only; the exact old
provider diagnostic was not recovered. Neither historical failure is erased.

Provider job/step metadata and exact tracked workflow, not raw job logs,
establish this ordinary acceptance at the recorded revision. No individual
test totals are inferred. The optional large-workload generation measurement
was skipped. The ordinary
balanced performance-command step succeeded; no new numerical performance
target, general platform/workload acceptance, formal proof, or branch
protection configuration claim follows from this run. Same-ref workflow
concurrency, the original commands, and other jobs remain unchanged.

## Lua diagnostic phase attribution (not official timing)

The [separate instrumented phase experiment](performance-data/b35701a0/generation-phase/metadata.json)
compares baseline/B1/B2 on Lua, preserving the failed first trace (non-monotonic
sampled procfs VmHWM) and complete second-run event/whole-process records
rather than assuming monotonically exact RSS. Actual retained generated
String capacities peaked at 4,042,450 versus 1,883,472 bytes for each capped
policy, but extra batches increased observed lowering wall time. All actual
diagnostic output trees match the respective normal binary reference.
This is not adoption or formal initial/long-term performance acceptance.


The [compaction-only diagnostic experiment](performance-data/b35701a0/compaction-phase/metadata.json)
preserved the original worker count and three batches, trimmed only meaningful
slack in finished strings in the admitted full small-module region, and
recorded all 32 instrumented observations/16 adjacent pairs with two exact
production output references. Full diagnostic retained capacity peak fell from
4,042,450 to 2,805,240 bytes (30.6% reduction), with identical retained string
length; diagnostic whole-process median peak fell from 11,728 to 11,168 KiB,
all eight full pairs lower (median 0.947). Whole diagnostic paired time median
1.046 and lowering phase median 1.090; the filtered negative control performed
no compaction. These are phase attribution and diagnostic results, not normal
release adoption or a proven 20x initial peak-RSS pass. A separate normal
compiler candidate must preserve the existing scheduler, exact output and
independent performance/repeat/correctness gates before adoption.


## Scoped binding ABI Hosted validation

The reviewable owned `recipes/abi` fixture and separate targeted CI job add
actual test requirements for C layout through explicit shim functions (size,
alignment and offsets), bounded pointer byte/string helpers, nullable and RAII
resource lifecycle, and guest/explicit host function-table slot callbacks
with typed runtime trap and signature checks. The raw generated wrapper still
uses GuestPtr to carry a function-table slot; the test never uses its memory
helpers on function slots. It does not claim fully automatic typed callbacks
or by-value aggregate/native C++ ABI support. The CAPI job separately builds
and links actual generated C11 and C++17 archive memory identity and quota
fixtures. Both use pinned SDK/Rust and offline test/package execution and
preserve separate actual receipts. The [first successful actual Hosted receipt](recipe-evidence/binding-abi-first-hosted.json) at 7f50da84 (CI run 52996591723/job 164092241394) verifies build/test/package exit 0 and both actual generated Rust integration tests, plus independent C11/C++17 generated archive link/run and live memory identity/quota. The [fresh committed-lock reproduction](recipe-evidence/binding-abi-locked-hosted.json) at 08c36c89, run 52997300879/job 164094614218, passed build/test/package and C/C++ again with identical complete crate and lock SHA. The exact generated lock is committed. Job setup, compiler success, skipped tests or cancellation are not ABI acceptance.


## Exact DuckDB relocation diagnostic

The [serial-mold actual Hosted failure](duckdb-diagnostics/serial-mold-hosted-failure.json)
at a94cef63/run 52991448298/job 164074780282 identified
`R_X86_64_GOTPCREL` against panic_bounds_check out of signed displacement
range (2,147,486,789), not an OOM verdict (OOM/kill deltas zero). The giant
actual constructor never executed. The [small actual generated diagnostic](duckdb-diagnostics/large-model-small-stage.json)
then linked the same tiny split fixture with `-C code-model=large`, passed
eight unchanged tests, and confirmed 86 prior displacement-limited
references replaced by 86 actual ELF GOT64 references, zero old form.
A distinct first local attempt stopped before compilation due to the
workspace guard and redundant named-toolchain download. The targeted
existing Hosted constructor job now requires native tiny ELF + runtime
preflight before the unchanged giant generated test, and uses large code
model only for this isolated job. Hosted linker version and remaining
relocations/binary size/actual giant link, ctor equivalence and SQL
remain unverified; no global codegen change or OOM claim.

## Current verified independent and actual proof increments

- [Scalar floating arithmetic totality](../verification/wasm_float_arithmetic_total_evidence.json): independent source 398/0 and seven exact intended negative claims; all admitted same-format add/sub/mul/div results have witnesses, uniqueness applies only within the selected deterministic/non-NaN scope. Not a native emitted arithmetic or full IEEE proof.
- [Widening SIMD memory](../verification/wasm_simd_extended_load_evidence.json): independent 202/0, ten precise negatives; exact eight source bytes, signed/unsigned lane widening and whole-store out-of-bounds failure. Shared/native emitted SIMD proof open.
- [Arbitrary named actual bitcounts](../verification/typed_bitcount_initial_evidence.json): seven named exports, six actual deduplicated dispatchers, six 31/0 positive runs and twelve exact negative controls; ordinary 11,340 cases pass via raw/typed APIs, graph two packages. Unsupported input is rejected before generation or solver; prepare-only remains unverified.
- [Hosted exact terminal literal Kani](verification-evidence/optimizer-terminal-literal-hosted.json): both width lanes completed 267 positive properties and 12 covers each, ten exact intended mutant failures and ordinary 30,720 finite cases. Separate from unsupported exact literal syntax in Verus and independent arithmetic theorem.

- [Independent SIMD floating lanes](../verification/wasm_simd_float_evidence.json): 410/0, eight exact intended negative claims rejected. Per-lane Float add/sub/mul/div admissibility and conditional uniqueness, sign, comparison masks, min/max and typed vector step; full bytewise uniqueness, native SIMD and generated refinement open.

The [first native Windows matrix](verification-evidence/windows-native-first-failure.json) reached exact pinned native platform Rust/Node and locked dependency setup on both x64 and ARM64, then failed a synthetic canonical-versus-8.3 path spelling comparison before compilation/execution. Both terminal failure receipts retained. Corrected only the synthetic expected path and actual same-file/alias/distinct-file controls; no native gate changes. One scoped retry approved; actual test status remains unverified.

[The second native Windows run](verification-evidence/windows-native-second-failure.json) passed native machine identity, build and five actual flex tests per lane, then both actual library executables exited101. The exact failing assertion is not available in the public job log. Other suites were not reached; no full Windows acceptance. One Windows-only observer retry adds bounded sanitized test/assertion output and independent remaining suite execution but preserves aggregate failure.

- [Bitcount reusable sidecar](../verification/typed_bitcount_sidecar_evidence.json): actual exact producer31/0 and source-free two-call downstream1/0 with three exact negatives and five identity tamper refusals. Ordinary same actual 11,340 native calls retained; no new case or native Instance refinement claim.
- [Stateful reusable sidecars](../verification/typed_store_sidecar_evidence.json): actual global producer5/0/consumer2/0 and memory producer16/0/consumer1/0, each three precise negatives and five identity tamper refusals. Ordinary same actual 72 global and 768 memory cases retained; no new ordinary or native Instance refinement claim.
- [Independent resolved exception source](../verification/wasm_exception_semantics_evidence.json) 169/0 and ten exact negatives, and [GC basic refs](../verification/wasm_gc_refs_evidence.json) 12/0 with nine negatives plus [reference-control](../verification/wasm_gc_ref_control_evidence.json) 18/0 and seven negatives. These establish scoped checked source relations only, not actual compiler/native GC or exception runtime refinement.

[Inert structured i32.add helper experiment](performance-data/i32-helper-hosted-plan/README.md) prepared for one standard Hosted runner, with exact three candidate/reference/width-mutant compiler source trees, C source proof and actual optimizer/TLA pin replays, D affected emitted proof and ordinary controls, ten structural normalized workload pairs and raw source bytes only (no timing), and independent actual ordinary single/split2 typed/raw/fuel/trap witnesses. Synthetic completion and 17 rejection controls passed; actual compiler, generated artifacts and solver replays in this experiment are not yet executed. No helper source has been adopted into main.

[The third native Windows diagnosis](verification-evidence/windows-native-third-diagnosis.json), run 53015466384, observed both native library failures at the same test assertion, with all 21 independent flex/SIMD/snapshot/table callback cases passing per lane. A verbatim rooted path can normalize parent components during join. The narrow test-only correction retains the original production path gate and constructs the exact invalid component directly; the exact existing output module passes 3/0 on Linux. A Windows-specific independent no-capture shape oracle and complete existing regression runs remain required. All three old terminal failures are retained.

Additional actual formal cuts now registered: projected [GC heap](../verification/wasm_gc_heap_evidence.json), [heap invariant](../verification/wasm_gc_heap_preservation_evidence.json), [bulk array](../verification/wasm_gc_array_bulk_evidence.json) and [array invariant](../verification/wasm_gc_array_preservation_evidence.json); exact [emit counter 3/3 mutants](../verification/optimizer_emit_threshold_initial_evidence.json) under an explicit projected flush contract; [named division](../verification/typed_division_initial_evidence.json) 7 exports/6 dispatchers, 56 positive obligations, 20 exact intended failures and 12,096 ordinary calls, plus [signed division source-free reuse](../verification/typed_division_sidecar_evidence.json) producer16/0, consumer1/0, each of 5 exact negative/tamper controls. These are bounded/model/artifact proof cuts, not native full Instance or full compiler source semantics closure. Fresh aggregate remains separately pending.

The isolated [i32 helper structural experiment terminal partial receipt](performance-data/i32-helper-hosted-plan/actual-partial-stage-receipt.json), run 53015466308, completed 39 stages including C source/optimizer/TLA replays, all three actual compilers, ten normalized generation comparisons, and scoped ordinary fixture/width-negative checks; the first D actual i32 proof stage exited 1 without resource guard and the exact failure remains unknown. Later proof/ordinary stages and the full reporter were not reached. Candidate not adopted; no actual performance acceptance. A separately scoped one-candidate diagnostic is planned, not a repeat of prior successful stages.

The [first actual wide callback experimental run](verification-evidence/wide-callback-experiment/first-attempt.json) at 61188d33 had a genuine isolated candidate compiler, 11 independent valid inputs and successful **single-crate** native ordinary fixture. The split graph failed before native execution (all later negatives/regressions unexecuted). A [generation-only independent baseline control](verification-evidence/wide-callback-experiment/baseline-split-graph-receipt.json) verified explicit --split 1 is needed to achieve three groups with this four-body fixture; one bounded corrected retry targets the original strict five-package graph, not relaxed acceptance or a production change.

[One narrow isolated i32 helper proof-stage diagnosis](performance-data/i32-helper-proof-diagnosis-plan/README.md) is registered after the initial exact experiment failed at d-proof-i32. It builds one unchanged candidate and executes the original four operator proof gate, then the ordinary 1,008 calls only if proof passes. Future-job allowlisted diagnostic context, prior failure evidence, original source/tool/negative gates and resource limits retained. No duplicated C/normalizer/fixture work, native Instance support-probe, formal aggregate, performance claim or adoption.

The [fourth, corrected actual native Windows run](verification-evidence/windows-native-corrected-hosted.json) passed on both pinned native x64 and ARM64 runners. Both actual path shape records are root_verbatim=true, old_join_has_parent=false, raw_has_parent=true, establishing the exact original test-construction distinction; the identical real production path gate and rollback tests passed. Each lane passed the extra focused repeat and all 67 selected full library and integration inventory tests (134 distinct lane-specific suite passes total). Prior three failures remain recorded; no further retry or full platform/workload acceptance is implied.

[Wide callback second actual attempt](verification-evidence/wide-callback-second-attempt.json) run 53018371212 verifies the exact native single and true three-group guests, all ten independently valid negative native mappings, and the intentional arity-only wrong-result rejection. Cargo core list and combined native test commands both exited 0; stricter per-name inventory receipt failed, so full core/legacy compatibility is still unverified and C API/binding recipe gates were not reached. The remaining-only strict per-artifact inventory experiment will not repeat these already verified native wide cases. Candidate not adopted.

[i32 helper exact proof-stage diagnosis](performance-data/i32-helper-actual-diagnosis-stage-receipt.json) run 53018371164 failed at add positive actual leaf0 binary_slots postcondition (165 verified/1 error, one observed positive postcondition failure, no unrelated reported), after the exact fresh compiler succeeded. Remaining operators/mutants/ordinary were not executed; no adoption or runtime performance claim. Independent ghost-only bridge preparation/proof is a separate scope.

[Remaining-only wide callback compatibility gate](verification-evidence/wide-callback-remaining/README.md) registered after the exact second actual fixture evidence. It requires a fresh candidate identical to the two actual compiler binary hashes and exact Cargo JSON artifacts, individually selected native tests (46 library, 42 core, 21 C API plus explicitly ignored timing benchmark), and unchanged locked ABI recipe2/0+3 exact compile-fail controls. Independent tiny actual parser control and nested stdout/tamper synthetic suite passed. Already-verified single/split3 ordinary, ten negative mapping/native checks, and arity mutant are not repeated. Full remaining actual evidence and adoption still pending.

[Independent source-only i32 ghost bridge and bounded exact new overlay experiment](performance-data/i32-helper-ghost-bridge-plan/README.md): oracle/contract/runtime source unchanged, exact old and new candidate trees differ only by eight erasable ghost lines in verification/verify_i32.py. C source bridge 185/0 and three exact 187/3 negatives (two successful fixture checks after earlier rejected control), not actual emitted caller proof. Fresh actual add positive overlay must erase to the exact previously observed SHA c3ba5b0551ef72cac32ff2321688856e6f098c3ff6cbaaed68c898f65fee9218 before any ordinary acceptance; only original four ops and conditional ordinary1008, all prior failure evidence kept. No production adoption.

[Independent W03 two-child environment/ABI fixture](verification-evidence/w03-env-children-experiment/README.md): historical existing component compiler exact genuine generated split0 Rust and ordinary26/0 passed without runtime template replacement, but current component graph/string lift/lower/runtime source differs, so not current-source evidence or adoption. One test-only exact current seed-adopted baseline experiment uses fresh wit compiler, split integration/new nested regression, independently generated unmodified split0 ordinary and exact valid WAT alias mutation rejection. Runtime source unchanged; the actual current complete experimental gate was pending at this checkpoint and is superseded by the successful [fresh result below](verification-evidence/w03-env-children-hosted-observation.json).

[Current adopted Preview2 seed-source platform replay](verification-evidence/platform-post-w03-native-replay.json) at 3b629a51: native x64/ARM64 Windows run53020648445 completed 67/0 per lane, both independent focused exact path shape checks retained; native Linux musl run53020648434 completed67/0 and actual static ELF generated callback guest graph5 exit0. Latest docs-only main9dc887d5 has identical compiler inputs. Full platform/workload profiles remain open.

[W03 fresh exact two-child environment experimental result](verification-evidence/w03-env-children-hosted-observation.json) run53021027631/job164174052901 passed two exact integration tests, current-source genuine split0 native ordinary guest with 26 assertions/4 host calls/two separate memories, and the deliberately aliased right child failed the exact saved-list runtime assertion after successful compile (exit101). The three exact test-only source files are adopted; no Runtime/host capability changes. Only the two specific tests of 65 discovered were executed in this gate, not full 65/0.

New independent source proof cuts: [SIMD float uniqueness](../verification/wasm_simd_float_unique_evidence.json) 418/0+three exact negatives and [exact ordinary predicate wrapper](../verification/wasm_simd_float_unique_ordinary_evidence.json) reverified normalized 423/0+one intended negative (one trailing-space-only change, prior receipt held), [SIMD integral float lanes](../verification/wasm_simd_float_integral_evidence.json) 434/0+five exact negatives. Prior control rlimits retained as not accepted; native emitter and full compiler/Instance proof remain unverified.

[Actual ghost-only i32 proof retry](performance-data/i32-helper-actual-ghost-bridge-success-receipt.json) run53021027649/job164174055596 passed exact old add overlay erasure digest c3ba5b0551ef72cac32ff2321688856e6f098c3ff6cbaaed68c898f65fee9218, actual add166/0 (3 intended negatives), mul165/0 (2), and/rotl166/0 each (2 each), ordinary1008/0. Prior proof failures and independent source bridge records retained; this is only the four-operand experimental proof stage, not candidate adoption, other affected dispatcher/ordinary proofs, formal aggregate or performance. No subsequent workflow or production change implied.

For integrated evidence versus remaining acceptance and prioritized open scopes, see [remaining acceptance priorities](remaining-acceptance-priorities.md). It distinguishes actual bounded passes from full target/workload/proof completion.

[Independent SIMD square-root lane mathematical proof](../verification/wasm_simd_float_sqrt_evidence.json) actual409/0 and four intended negatives (410/4), [exact ordinary logical wrapper](../verification/wasm_simd_float_sqrt_ordinary_evidence.json) actual414/0 and one intended negative (414/1); base and actual source digests checked, original direct negative rlimit not accepted. Native/actual emitted SIMD and whole unary-vector proofs remain open.

Read-only post-Preview2-seed bounded Kani run status at source 3b629a51: [chain and signed remainder](https://github.com/mkusaka/igata/actions/runs/53020648583) three jobs succeeded and optimizer flush was skipped; [six float sign cases](https://github.com/mkusaka/igata/actions/runs/53020648523) and [eleven memory-width cases](https://github.com/mkusaka/igata/actions/runs/53020648533) all jobs succeeded. These are workflow status observations, distinct from the already recorded exact per-case solver/ordinary receipts. No full flush/native or complete aggregate proof is inferred.

[Independent SIMD sqrt whole-vector identity](../verification/wasm_simd_float_sqrt_whole_evidence.json) actual422/0 and four strict intended negatives; conditional mathematical equality, native/ordinary-NaN-producing lane behavior separate. [W03 seed abstract byte frame](../verification/w03_seed_frame_evidence.json) actual4/0 and three intended negative postconditions (4/3), all u64 and admitted aligned memory32 16-byte region, exact order/readback and untouched outside bytes. This is F01 mathematical source evidence, not a proof of the W03 implementation or host capability. Existing ordinary W03 results remain separate.

[W03 abstract string descriptor and payload frame](../verification/w03_string_frame_evidence.json) actual9/0 and three intended postcondition rejections (9/3; four reused proof obligations counted, not new scope). Source mathematical frame only, native/allocator/UTF-8 and actual generated component linkage unproved.

[Historical runtime performance evidence P01–P04](performance-data/p01-p04-remaining-matrix.md) cross-checks exact old public job logs and historical harness pins, not new measurements: de59 selected mix/ring/calls median relative to native C 1.001/1.129/1.001 and Wasmtime 0.750/0.843/0.455 pass both thresholds in that measured cohort; fresh/warm inner instance distributions and single process launch are distinct. Overall historical differential job failed at the later LLVM-pass timing report, despite successful prior actual measured stages. P04 paired polling comparators both meter fuel; isolated metering overhead, latest matched cohort and full performance acceptance remain unverified.

[SIMD integral-rounding whole-vector independent source cut](../verification/wasm_simd_float_integral_whole_evidence.json) actual447/0 and four intended negatives; conditional exact byte identity for each of four operations, no native/emitted/ordinary-NaN or compiler-wide proof.

[Independent W03 child memory map and frame](../verification/w03_child_memories_evidence.json) actual13/0 and three intended negative postconditions (13/3; nine reused). Distinct resolved indices are an admission precondition, not a theorem that the actual linker assigns distinct memories. Mathematical noninterference/commutation and alias witness are separate from actual ordinary regression/alias mutant.

[Fresh actual full pinned Wasm specification replay](full-spec-post-w03-hosted-evidence.json) on 3b629a51 (post-Preview2-seed source), run53020648471/job164172841887, terminal success. Exact 330 scripts, 60,160 invocations and 6,397 negative cases, unsupported0, actual Rust harness1/0 with two other tests filtered; 1,374.38s. Manifest, runner and harness pins match the earlier full pinned run; new distinct log/artifact digests recorded. No expanded proposal/profile or later-source acceptance follows.

[Independent W03 single-scalar UTF-8 mathematical proof](../verification/w03_utf8_scalar_evidence.json) actual18/0 and four intended strict negative postconditions (18/4). Valid scalar and shortest form forward/reverse encoding relation, no actual runtime, stream, UTF16, allocator/native or compiler refinement.

[Independent W03 mathematical UTF-8 text and descriptor](../verification/w03_utf8_text_evidence.json) actual35/0 and three strict intended negatives (35/3; 27 prior obligations included), abstract admitted text encoding and frame with byte-length/capacity preconditions, no native/actual compiler claim. [Independent SIMD integer/float standard conversion source](../verification/wasm_simd_float_int_convert_evidence.json) actual457/0 and six intended controls, independent saturation/low-lane/zero/sign/rounding and conditional whole-byte identity, no native/emitted/relaxed or whole compiler result.

[Formal aggregate registry preflight failure and constrained correction](verification-evidence/formal-w03-negative-registry-correction.json): run53023967035/job164183897790 failed before aggregate solver because the exact independently checked W03 negative names differ from the existing `incorrect_` convention. Setup compiler and pinned tool passed; dependent ordinary stage lacked proof-suite JSON, and artifact preservation failed. Preserve that terminal failure; no aggregate success. The correction pins five immutable W03 negative sources by SHA, complete expected names/count and actual exact primary line/column; legacy naming/diagnostic/marker/minimum/exit gates retained. Existing synthetic parser suite actually passed 18/0, including corruption controls and historical exact receipt checks without altering source/log bytes. Fresh aggregate solver/ordinary execution remains unverified.

[Fresh post-Preview2-seed GoogleSQL and engine replay](large-workloads-post-w03-hosted-evidence.json) at 3b629a51, terminal success run53020648458. Default actual GoogleSQL library280/0/4 ignored (767.08s), same generated prepared-plan and native-projection timing cases each1/0 (2.70s and 3.19s). Actual engine initialization test1/0 (1.47s); separate prior full OpenDP run retained, no opt-in inference here. Exact script/lock/decoded log digests recorded. No full current workload or performance acceptance.

[Independent SIMD float width conversion source result](../verification/wasm_simd_float_width_evidence.json): actual454/0 and six strict intended negatives, import-only correction of preserved first compile failure. Independent finite round-trip, ignored high/zero-high and conditional identity, no native/emitted or ordinary NaN uniqueness claim.

[Independent W03 argument-list model](../verification/w03_argument_list_evidence.json) actual42/0 and strict44/3 (two additional true negative-fixture witness helpers, three exact negative controls), prior failed controls separately retained. Distinct element/byte length model and frame under independent capacity/preconditions, no native/emitter/host proof. Existing strict negative registry recognizes only the exact pinned source/three false obligations and two specifically named true witnesses, with minimum44 in its negative run.

[Independent SIMD standard sign/comparison/minmax mathematical cut](../verification/wasm_simd_float_misc_whole_evidence.json) actual430/0+430/7 and [exact double-negation logical bridge](../verification/wasm_simd_float_misc_whole_neg_bridge_evidence.json) actual433/0+433/1 intended only. Original direct negative rlimit preserved and unaccepted. Source-level independent operations only; pseudo min/max, relaxed/native/actual compiler refinement separate.

[Historical actual emitted discriminant helper contract](../verification/w03_discriminant_evidence.json) actual3/0 and three strict one-edit executable body control failures (3/3). Receipt binds exact old emitted function/body/ghost erasure and ordinary source identity; not current generated module or native usage proof. New existing-suite entries classify this executable fragment separately from source-only mathematical proof negatives and record offline provenance and exact operand mutant checks; no fresh compiler or workflow.

[Independent SIMD pmin/pmax mathematical cut](../verification/wasm_simd_float_pseudo_minmax_evidence.json) actual425/0 and five exact expected negative postconditions (425/5). Strict-order pseudo operations preserve original selected operand bits including left ties/unordered; no relaxed/native/emitted execution or compiler-refinement claim.

[Historical exact-profile W03 generated helper contract and source-free consumer](../verification/w03_discriminant_sidecar_evidence.json) actual3/0 producer,2/0 consumer,0/1 intended wrong client; ten identity/profile/bundle rejects. Verified source and reproducible receipt only; binary proof artifacts not published. Registry distinguishes recorded historical sidecar evidence from actual freshly built artifact/ordinary Cargo cases. No current-main, native/ordinary runtime, general Wasm or whole downstream proof-emission claim.

[Independent UTF-16 scalar mathematical proof](../verification/w03_utf16_scalar_evidence.json) actual23/0+23/4 strict, 18 reused prior obligations. No native/actual compiler, source-linked IO/runtime/performance claim.

[DuckDB bounded opt-s giant actual terminal failure](verification-evidence/duckdb-constructors-opt-s-terminal-failure.json) run53012826988/job164146656924 at the exact successful representative source a8850b266. Tiny actual8/0, official generation/lock/metadata accepted, and actual official giant build/link exit0 in 5,754.098s (max child RSS2,040,508KiB; final watched bytes1,415,122,944). **Guarded execute-stage Python process failed exit1** after0.481s, no accepted official oracle (null), compact reason official-execute not completed; actual native child launch/return and underlying runtime diagnostic unknown. The compact failure excerpt reads build-errors.log, not the execution log. Raw official decoded job log, stage receipt and artifact metadata pinned; no artifact content access, no unapproved retry. Build/link milestone does not establish constructor success or SQL lifecycle. Prior GOTPCREL/PC32 failure evidence retained.

[Independent UTF-16LE stream model](../verification/w03_utf16le_stream_evidence.json) actual34/0+34/4 intended controls, 23 prior included. [Abstract spool ordinal/concat normalized exact proof](../verification/spool-math/receipt.json) fresh11/0+11/5, prior one-byte whitespace/raw log strict rejection preserved, identical raw logs embedded. Exact input bytes/descriptors assumed, actual emitter/IO/performance unproved. [Restricted relaxed SIMD min/max independent math](../verification/wasm_simd_float_relaxed_minmax_evidence.json) actual438/0+438/7, fixed-choice deterministic/non-NaN admitted scope, ordinary nonzero-choice NaN and native/process config/emitter unproved.

[Historical emitted component allocation/work-budget debit](../verification/w03_debit_evidence.json) actual7/0+8/3 exact body mutations. Helper-local exact decrement or resource-limit error preserving initial budget; not instruction fuel, native Instance, all caller rollback or current compiler proof. Existing historical source-only checker and separate strict executable registry; no fresh ordinary build.

Independent new exact receipts: [finite FMA](../verification/wasm_simd_float_relaxed_fma_finite_evidence.json) 425/7, [divergence](../verification/wasm_simd_float_relaxed_fma_divergence_evidence.json) 434/5, [full same-format FMA mathematics](../verification/wasm_simd_float_relaxed_fma_full_evidence.json) 437/8 (positive/negative scope independent of actual runtime/global choice). [Historical span](../verification/w03_span_evidence.json) 9/0+10/3 local positive-alignment exact executable contract and [debit source-free sidecar](../verification/w03_debit_sidecar_evidence.json) 8/0+1/0+0/2 with 11 guards recorded only, no artifact binary published. [String-lift](../verification/w03_string_lift_evidence.json) 45/4 and [UTF16 ASCII](../verification/w03_utf16_ascii_evidence.json) 42/4 abstract/source-anchor only; [spool range](../verification/spool-range/receipt.json) 19/6, [reachability](../verification/reachability-math/receipt.json) 9/6, [stable filter](../verification/stable-filter-math/receipt.json) 6/6 math only. Distinct positive actual and strict negative counts, old refused controls retained. [DuckDB observer](verification-evidence/duckdb-execute-observer-source/receipt.json) pure source prototype synthetic8/0 and exact existing tiny raw/ELF read-only reparse8/0; no new launch, giant wrapper failure root cause unknown, no future retry authorized by this receipt.

Independent scoped evidence: [relaxed truncation](../verification/wasm_simd_float_relaxed_trunc_evidence.json) actual464/0+464/8 (deterministic or R0 all inputs; ordinary R1 finite nonzero in-range only), [relaxed swizzle/laneselect](../verification/wasm_simd_relaxed_select_evidence.json) actual194/0+194/9 (fixed choices, deterministic override, precise shared-domain equivalence); no native/process-configuration proof. [Earliest-error](../verification/earliest-error-math/receipt.json) actual13/0+13/4 and [rollback](../verification/output-rollback-math/receipt.json) actual12/0+12/4 are conditional abstract math without actual error/cancellation or filesystem behavior. [Historical nested load-number helper](../verification/w03_number_evidence.json) actual14/0+14/3 exact three executable mutants with original failed proof/unsupported mutant retained; arbitrary slices of length <=8, trusted std specs, not fresh compiler/native or caller refinement.

The [actual corrective residual helper run](verification-evidence/i32-helper-residual-8-6-actual-success.json) succeeded on the exact experimental fbedfd tree: all eight remaining proof stages and six ordinary stages, 4,300 ordinary cases, plus the earlier distinct 1,008-case four-op receipt (historical scoped sum 5,308). Both preceding failed runs remain recorded. No experimental source adopted; Kani exact source pin replay, representative size/time/RSS, generated compile/runtime and broader refinement remain separate.

[Latin1 mathematical/source-anchored cut](../verification/w03_latin1_evidence.json) actual43/0+43/4, earlier failed attempts retained, no native iterator/encoder equivalence; [parent-chain abstract finite rank](../verification/parent-chain-math/receipt.json) actual9/0+9/4, assumes valid prevalidated ranks/indices; [historical numeric-helper source-free sidecar](../verification/w03_number_sidecar_evidence.json) actual17/0 producer,2/0 client,0/2 specific pre/post failures and 11 strict identity/shape/bundle controls. Initial failed producer and partial unsealed VIR retained as not accepted, no binary publication, second historical artifact/current compiler/native caller/general translation not established.

Independent [Q15 signed relaxed vector arithmetic](../verification/wasm_simd_relaxed_q15_evidence.json) actual215/0+215/8 and [exact equivalent choice-divergence bridge](../verification/wasm_simd_relaxed_q15_choice_bridge_evidence.json) actual217/0+217/1. Standard clamp or alternate min-pair result is distinct at fixed choices; original initial failed proof and direct rlimit control retained as not accepted. No native/production/global configuration claim. [Parent/bucket composition](../verification/parent-bucket-math/receipt.json) actual33/0+33/4, 24 previously verified imported obligations included, 9 additional; old recommendation-note gate refusal and exact correction retained, conditional abstract sequence/event/ordered trace only, not actual Module extraction/observer/closure/implementation/performance.

[Historical number caller inventory and normalized frame mathematical cut](../verification/w03_number_callers_evidence.json) actual22/0+22/4 exact named controls, four lexical `number` uses/eight `load` uses in one historical pinned generated source, static signatures word4 only. Word8 proof conditional; prior failed attempts retained, no proof all native callers satisfy capacity/descriptor bounds, no actual new compiler or runtime equivalence.

[Fresh DuckDB tiny native observed constructor gate](verification-evidence/duckdb-observed-tiny-actual-success.json) actual run53030576716/job164205703671 accepted original exact 8/0 unfiltered tests and new observer: four actual opt-s libraries, selected ELF binary identity verified, launch attempted, native child exit0, execute-wrapper exit0, exact named oracle, guard none and bounded raw diagnostic inventory. This is a separate accepted tiny observation, not the old giant execute diagnosis. [One bounded observed giant retry](verification-evidence/duckdb-constructors-opt-s-observed-plan/README.md) preserves prior giant actual link success and unknown execute-child result; same native flags/source/oracle and new tiny-qualified diagnostic, official giant oracle still not established.

[Independent relaxed dot pair arithmetic and vector packing](../verification/wasm_simd_relaxed_dot_pair_evidence.json) actual232/0+232/8 exact, fixed coupled unsigned RHS/wrapping or saturation choices, common nonnegative RHS equality, concrete distinct outputs and conditional whole-vector uniqueness. Initial import-only failure retained; no actual native/process-global selector or caller proof.

[Typed Product/Sum normalized finite layout tree mathematical cut](../verification/w03_number_tree_evidence.json) actual30/0+30/7 strict, earlier28/1 preserved; local normalized certificates and descending child IDs imply aligned contained numeric fields, selected sum tag/payload disjoint, concrete nested non-vacuity. Includes 22 prior obligations; no actual certificate generation, canonical native runtime/caller/sysroot/entire compiler refinement.

[Relaxed dot-add projected mathematical cut](../verification/wasm_simd_relaxed_dot_add_evidence.json) actual244/0+244/8 strict; prior241/1 and242/1 readback proofs rejected, then proof hints only. Same coupled raw RHS choice and separate pair-width choice, modulo32 accumulation, common-domain and concrete divergence witnesses; no native/global selector/caller proof. Separate [exact candidate Kani replay](performance-data/i32-helper-kani-plan/README.md) is scoped to same-slot, terminal32/64 and actual generated chain only, original strict results and source identity, still not an accepted actual receipt; no unchanged flush retry or unrelated matrices.

[Independent standard signed i16 dot projected mathematics](../verification/wasm_simd_standard_dot_evidence.json) actual253/0+253/4 exact, product range, pair modulo32 including concrete min-pair wrap and all four output lanes. Original251/1 concrete hint failure retained, no native/compiler refinement. The first [exact candidate Kani identity preflight](performance-data/i32-helper-kani-plan/actual-first-identity-failure.json) failed before candidate patch, compiler or solver. Its map/scalar mismatch is reproduced with the actual existing fixture; strict corrected exact two-entry identity and one retry are separate, later source/proof commands unmodified, no actual Kani result attributed to the failed attempt.

[Exact isolated normal G/R helper benchmark](performance-data/i32-helper-normal-gr-plan/i32-helper-normal-performance-scope-plan.md) one candidate/baseline cohort and two fixed seeds; full synthetic evidence/normalization controls independently passed, actual metrics pending separately. Complete measurement is distinct from threshold acceptance, native isolated poll overhead, and production adoption. The separate Kani replay is not timed with G/R.

[Historical exact emitted realloc slot slice](../verification/w03_realloc_slots_evidence.json): f3/f8 equal 213 emitted bytes, WAT 11 instructions independently decoded against pinned core Wasm semantics, unrestricted raw-u64 positive182/0, concrete canonical positive187/0 and three exact executable mutations187/3 only; prior unrestricted/cast-advice and earlier canonical non-strict runs retained as rejected. Slot and wrapping value/zero-extension relation and unaffected scratch proved on slice. No whole-function, global update, fuel/polling, native Instance, fresh compiler or second fixture claim. [Projected typed integer SIMD relation](../verification/wasm_simd_relaxed_int_steps_evidence.json) actual265/0+265/8, prior262/1 rlimit rejected; fixed abstract Q15/dot/dot-add/std-dot relation projected onto typed operand stack, pc/prefix/locals/store, errors distinct; emitter/fuel/actual native execution not proved.

[Copy-elision exact source branch and independent two-step endpoint math](../verification/wasm_copy_elision_evidence.json) actual168/0+168/5, conditional live typed-equal source/destination; intermediate get/set stack differs, actual BTreeMap/CFG/alias selection/fuel/native unproved. [Greedy batch abstract budget and ordinal progress](../verification/greedy-batch-math/receipt.json) actual9/0+9/4, initial7/2 proof-only hint correction retained, encoded budget math not actual allocator/RSS/scheduler/native/performance. The [corrected Kani run](verification-evidence/i32-helper-kani-corrected-resource-failure.json) passed actual exact candidate patch/compiler and locked CLI/official bundle fetch; setup stopped on unchanged 3 GiB filesystem growth guard, no proof solver cases reached; no unchanged retry or cap relaxation.

[Abstract versioned aliases and typed local-get substitution](../verification/wasm_copy_versions_evidence.json) actual180/0+180/5 strict, exact source branch linked, reserved parse failure retained. Arbitrary finite write/copy/barrier trace and fresh timestamps invalidate inbound aliases; actual BTreeMap rule selection/index overflow/whole pass not proved. [Stable minimum-load abstract placement](../verification/minload-math/receipt.json) actual14/0+14/4, conditional finite ordered weights and tie/index policy, exact projection/sums/spread/first-positive fill only, not actual scheduler or optimality. [Float-vector typed projection](../verification/wasm_simd_float_relation_steps_evidence.json) actual450/0+450/10, prior449/1 proof hint retained; pure 1–3 vector operand order/relation, prefix/locals/store and pc, previous arithmetic equivalence/FMA total witness; no mixed scalar/native/fuel/emitter/global selector and no complete translation. [Standalone pinned Kani setup footprint](verification-evidence/kani-setup-footprint-plan/README.md) is one separate setup-only resource observation after prior combined setup guard, no candidate or solver and no cap change; actual report pending.

[Certified finite copy-elision sequence](../verification/wasm_copy_sequence_evidence.json) actual187/0+187/6, prior version/live alias and two-step endpoint math composed, metadata certificate gates and non-vacuous finite mixed program. No actual certificate construction, BTreeMap/CFG/fuel/native or all optimizer proof. [Integer SIMD unary and unsigned rounding average math](../verification/wasm_simd_integer_unary_avg_evidence.json) actual208/0+208/8 strict, prior ambiguous import not verified, exact modular MIN abs/neg, popcnt bounds, unsigned ceil average and whole lanes, native/emitter unresolved. [Normal G/R actual partial receipt](verification-evidence/i32-helper-normal-gr-partial-receipt.json) records earlier independently completed stages and filtered child-process exit0, failing outer acceptance before compact numeric thresholds; static missing `check_filtered` import fits the failure, precise actual unlogged exception not established. No whole benchmark pass, threshold claim or candidate adoption.

[Actual standalone exact minimal Kani setup qualifier](verification-evidence/kani-standalone-minimal-setup-actual-success.json) run53034496431/job164218698340 succeeded: isolated profile default then minimal, exact stable/beta/Kani versions and three base components, all setup stages exit0/guard false, original 3 GiB cap and OOM counters unchanged. Measured global growth peak 1,964,326,912 bytes, headroom 1,256,898,560 bytes under original cap, final installed beta allocated 614,338,560 bytes; prior [standalone setup process passed but identity failed](verification-evidence/kani-standalone-setup-actual-footprint.json) (beta allocation1,645,002,752, prior global peak3,026,219,008). No candidate or solver in either standalone qualifier; no same-slot/terminal/chain success inferred. The distinct previously authorized combined proof attempt under unchanged cap must still furnish actual proof receipts.

[Standard SIMD integer reductions](../verification/wasm_simd_integer_reductions_evidence.json): actual209/0+209/7 strict independent mathematical any_true, all_true and bitmask sign/zero-high relation; previous208/1 proof hint failure retained. [Historical exact realloc contract derivation and proof-source client](../verification/w03_realloc_contract_evidence.json): actual184/0 generated overlay,186/0 client,186/3 one exact precondition and two exact postconditions; 15 shape/identity rejects and prior client185/1 retained. WAT11/213-byte f3/f8 slice only; source consumer imports proof source, not a source-free sidecar. No native Instance/fuel, whole-function, general compiler, fresh generated artifact or runtime verification implied.

[Typed scalar-result SIMD reduction projection](../verification/wasm_simd_integer_reduction_steps_evidence.json): actual212/0+212/6 strict, top vector replaced by I32 with exact pc/prefix/length/locals/store and distinct invalid shape/type/admission. Earlier delimiter parse failure retained; no native, compiler, emitter, fuel or runtime claim.

[Complete scoped Kani minimal-profile replay on the exact experimental i32 helper tree](verification-evidence/i32-helper-kani-minimal-replay-actual-success.json): [actual run 53034922495](https://github.com/mkusaka/igata/actions/runs/53034922495), job164220128288 success. Exact candidate compiler SHA601034d2, fbedfd tree, strict minimal beta three components and Kani0.69/CBMC6.11; 21 guarded commands exit0, all four same-slot/terminal32/terminal64/chain stage receipts complete. Five positive bounded harnesses, 15 exact intended mutation rejections, covers and property counts recorded individually; 32,016 enumerated ordinary cases from same-slot and terminal32/64 (chain marker does not report an ordinary count). Prior identity and resource failures retained; no flush4/16, whole compiler, native Instance, current main or performance selection claim. Candidate unchanged and not adopted.

[Store window endpoint fusion and overwritten-store elision](../verification/wasm_store_windows_evidence.json): actual176/0+176/6 strict independent typed two-step endpoint math; exact immutable optimizer branch anchors, arbitrary full store/final frame, explicit intermediate stack/local and side-entry distinctions. Previous175/1 with advisories retained. Actual visitor, source selection, fuel and native refinement unproved.

[Standard SIMD integer width-changing operation relation](../verification/wasm_simd_integer_width_ops_evidence.json): actual246/0+246/8 strict independent extend low/high, extmul, pairwise add, saturating narrow and exact lane order/readback. Initial negative ambiguous import rejected before solver; module qualification only. Not actual compiler, native, emitter, fuel or runtime refinement.

[Abstract metered schedule composition for certified store windows and copy pairs](../verification/wasm_meter_schedule_evidence.json): actual188/0 local-window and197/0 multi-pair context,188/5 strict refutations. Under identical original entry/live layout and identical sampled interrupt trace, original schedule accounting, first pre-effect store/trap/reason and remaining fuel preserved; source anchors exact. Actual native poll/atomics/wall time, planner original start/live/charge correspondence and all lowering remain unproved.

The exact scoped G/R benchmark's prior [partial failure](verification-evidence/i32-helper-normal-gr-partial-receipt.json) remains terminal failure: completed guarded processes do not establish all metrics/thresholds. The [source-only observer correction and full mocked parent orchestration receipt](performance-data/i32-helper-normal-gr-plan/observer-correction-synthetic-receipt.json) establish unchanged original gates/runner calls, explicit missing check_filtered import correction and gate-passed compact report coverage. The new single approved rerun uses the same immutable fbedfd candidate, two fresh compilers, pins, seeds, guard, original acceptance gates and final reporter. Synthetic output is not benchmark measurement. Production unchanged; no adoption.

[Conditional abstract hot/cold partition budget and classified ordinal composition](../verification/hot-cold-math/receipt.json): actual28/0 (14 previous LPT obligations rechecked,14 new) and28/5 exact intended refutations. Mathematical round/clamp, feasible capacities, stable classified ordinal coverage and positive occupancy. Actual Rust u128/usize arithmetic, producer classification/worker placement, emitted layout, runtime and performance unproved.

[Standard v128 bitwise mathematics](../verification/wasm_simd_bitwise_evidence.json): actual190/0+191/6 strict (one additional true concrete negative witness), bytewise not/and/or/xor/andnot, self identities and composition; no actual compiler/native/fuel proof. [Derived countdown reference loop invariant](../verification/wasm_countdown_derived_evidence.json): actual168/0+168/4 strict and 13 exact generator refusals, original pinned WAT affine CFG, invariant/rank/iteration stepping, all u32 and arbitrary iteration prefix/store. Executable reference loop, not an actual emitted Rust reconstruction; earlier fixed emitted proof remains separate. General source correspondence, actual emission and native/fuel remain open.

[Abstract sufficient global load and rounding bounds](../verification/load-bound-math/receipt.json): actual31/0 (14 prior LPT obligations rechecked,17 new) and31/5 exact mathematical refutations, conditional total/sum/weight and rounding bounds only. Actual u64/u128 arithmetic, host allocations, producer and performance unproved.

[Typed standard v128 bitwise result projection](../verification/wasm_simd_bitwise_steps_evidence.json): actual195/0+195/6 strict, exact ordered one/two top vector operands and unique result; pc/prefix/local/store preservation and invalid shape separation. No native/emitted/fuel/resource refinement claim.

[Conditional deterministic weight-descending/ordinal-ascending sort specification](../verification/sort-order-math/receipt.json): actual7/0+7/5 strict mathematical refutations, unique ordered result from exact membership/validity premises; no standard Rust sorting algorithm, producer extraction, runtime or performance claim.

Formal aggregate scheduling remains a separate acceptance condition. The existing workflow supersedes earlier push/pull-request runs for the same ref; canceled jobs or a partial aggregate stage do not establish a pass. No independent manual dispatch was completed. Keep the original concurrency cancellation policy and require a terminal exact-source aggregate proof plus ordinary-consumer receipt; local source cuts and scoped hosted proof successes are separately recorded evidence, not a substitute.

[Typed SIMD integer width-change result projection](../verification/wasm_simd_integer_width_steps_evidence.json): actual253/0+253/6 strict; extend/pairadd ordered unary, extmul/narrow ordered binary, valid result one vector and exact pc/prefix/locals/store, distinct invalid shape/type/width. No actual emitted/runtime/fuel/native or whole-compiler refinement.

[Exact source-anchored contiguous fill reference model](../verification/wasm_contiguous_fill_evidence.json): actual176/0+176/5 strict and six rejected decoder shape controls on pinned WAT14 instructions. Single iteration/all u32, nonwrapping prefix interval and partial OOB trap/store/frame; zero-count do-while still attempts first store. Initial175/1 retained. Actual emitted body/native/fuel/full wrap remain unproved.

[Abstract direct and buffered emission events](../verification/emit-events-math/receipt.json): actual16/0+16/5 strict, direct overtaking pending intentionally modeled, cold/hot boundary order, multiplicity and final flush invariant. No actual String, threshold/source correspondence, IO, cancellation, emission/throughput or production claim.

[Typed integer SIMD unary and rounded average projection](../verification/wasm_simd_integer_unary_avg_steps_evidence.json): actual213/0+213/6 strict, abs/neg/popcnt and ordered two-vector avgr_u to exact one result vector; pc/prefix/locals/store and shape/type/width rejection. No emitted/native caller/fuel/runtime/whole compiler proof.

[Abstract weighted flush threshold](../verification/flush-threshold-math/receipt.json): actual10/0+10/5 strict conditional pending bound, > cap rather than equal, newly emitted part may reach cap plus new fragment weight, cold/hot boundary behavior. No actual String/usize arithmetic, source IO, real memory cap, RSS or performance evidence.

[Typed standard/relaxed select, const and integer splat projection](../verification/wasm_simd_select_steps_evidence.json): actual201/0+201/7 strict, arity0–3 typed values, ordered shuffle/swizzle and bitselect, fixed relaxed swizzle/lane selection, exact pc/prefix/locals/store and invalid width/immediate/type/shape. Outside this proven model domain does not mean unsupported Wasm. No float scalar splat/mixed frame, actual runtime selector/emission/fuel or native refinement.

[Complete actual corrected helper normal G/R, rejected for adoption](verification-evidence/actual-normal-GR-success-rejected-receipt.json) ([exact 135 public compact records](verification-evidence/actual-normal-GR-public-compact-log.txt)), run53036185449/job164224311621 terminal success for the measured experiment. Exact fbedfd candidate and baseline, 640 rows/320 pairs, 32 structural cells, common ordinary10656/12096 per arm, runtime/build gates and filtered5 complete. Five full inputs reduce generated Rust by 2,004,372 bytes (3.67%), with all six selected paired guest binaries byte-identical and modest full generation paired time improvements; raw objdump digests differ and cause not established. Both seeds meet initial medians on only MicroPython/QuickJS/Graphviz, SQLite throughput9.8167/9.8084 MB/s misses10, Lua RSS21.9677/22.0583 misses20, all long speed/RSS fail, P04 isolation unmeasured. Paired ratios do not establish baseline absolute acceptance. This exact historical experiment does not establish current main performance or full native/compiler functionality. **Rejected under the pre-registered initial/long acceptance gate; candidate not adopted.** Prior terminal partial failure retained; no threshold change or rerun.

[Exact contiguous fill symbolic full memory32 wrap and first OOB](../verification/wasm_contiguous_fill_wrap_evidence.json): actual185/0+185/5 strict on previously decoded WAT reference, all legal symbolic memory32 sizes and u32 inputs including zero count full-cycle and wrap, exact first OOB partial stores and unaffected frame. Prior guard exit−9 with no summary and two open witness posts retained as failure. No real 4 GiB allocation, emitted/native Rust, fuel or all compiler refinement.

For the private memory32 forward byte-fill template, [the emitter](../src/lower/bulk.rs#L219-L255) prepays the first trip and either writes one span or checks before each further 64-element chunk. [Runtime](../src/runtime.rs#L498-L525) distinguishes interruption absence, cancellation, deadline and fuel. [Existing ordinary comparisons](../tests/optimizer.rs#L399-L411) compare fixed input results, fuel and memory; [the independent WAT proof](../verification/wasm_contiguous_fill_wrap_evidence.json) describes source stores and first OOB, not the emitted checkpoints. Equal final effects without interruption or at explicitly matched checkpoint observations and a bounded real-time cancellation response are distinct claims; intermediate written prefixes and destination/counter publication can differ between chunk and per-iteration observation. No arbitrary-time per-source-step equivalence, approved new response policy, native/dispatcher refinement or current generated-artifact proof is established. The further abstract chunk model remains unverified; no runtime change.

[Typed projected standard float sign, comparison, min/max and restricted relaxed min/max](../verification/wasm_simd_float_misc_steps_evidence.json): actual448/0+448/9 strict, prior positive with warning retained; corrected variant field names only and clean rerun. Exact frame/accepted choice preservation; InvalidShape, OutsideProvenDomain and RejectedChoice distinct, with ordinary nonzero-choice NaN alternatives outside this proof only, not invalid/trap/unsupported Wasm. No actual runtime process policy, emitted/native/fuel or mixed scalar/frame refinement.

[Typed float pseudo-minmax result projection](../verification/wasm_simd_float_pseudo_minmax_steps_evidence.json): actual429/0+429/7 strict, ordered top two vectors to unique exact pseudo result, pc/prefix/locals/store and invalid shape versus rejected output. Not actual emitter, native runtime choice, fuel or complete compiler proof.

[Abstract staged contiguous ordinal collector](../verification/staged-collector-math/receipt.json): actual12/0+12/6 strict, conditional exact ordinal admission, completeness, first ordinal error, no erroneous publication and sealed canonical output order; rejected earlier limit/notes and11/1 attempts retained. This is independent mathematics, not actual IO, scheduler/backpressure, output staging implementation or performance.

[Typed numeric unary float SIMD integral, standard saturating truncate/convert and restricted relaxed truncate projection](../verification/wasm_simd_float_numeric_steps_evidence.json): actual473/0+473/9 strict, generic abstract store unchanged and exact ordered vector result, pc/prefix/locals, rejection vs invalid shape vs outside proven domain. Ordinary relaxed exceptional NaN/Inf/zero/out-of-range alternatives outside proof cut only, not Wasm invalid/trap. No emitted/native process configuration/fuel or mixed scalar-frame claim.

[Historical emitted countdown batch fragment](../verification/wasm_countdown_batch_fragment_evidence.json): exact old 247-byte post-successful-tick segment within pinned 740B ordinary artifact, independently derived WAT invariant/rank/iteration prefix and abstract budget/frame; unrestricted admitted actual170/0 and three concrete executable assertion mutations174/3 including a true admitted witness, 16 exact identity/shape/erasure rejects. Independent local no-output positive/negative generator replay matched both hashes and all16 rejects from named retained historical sources; no new ordinary generation or guest. Prior syntax/cast-advice strict failures retained. Actual outer entry/exit, native dispatch/poll/cancellation/fuel generalization and newer mixed CFG are unproved.

[Read-only retained C09 lexical density census](performance-data/lexical-density-census/receipt.json): actual ≤1s CPU aggregate scan on prior retained part-byte sums, not a new generated tree/compiler or timing comparison. Optimistic all typed-method shell gross reduction including i32.add: MicroPython308,068 vs original long-density gap1,291,367 bytes; QJS990,040 vs934,471 gross only; SQLite608,115 vs1,329,224. Lexical i32.add count differs from exact G/R matched expansions on three inputs. No AST/provenance, net helper cost, actual source change, performance or adoption claim. Portable read-only recipe retained with exact prior source/receipt identity; recipe path adaptation not rerun.

[Generic vector-only unary relation projection](../verification/wasm_simd_unary_relation_projection_evidence.json): actual5/0+5/8 strict standalone abstract store<S> frame/ordered input/result and exact distinction Invalid/Outside/Rejected with distinct permitted choices; reusable mathematical prerequisite only, no operator semantics coverage by itself, no compiler/emission/native/runtime/fuel claim.

[Formal aggregate generic-function registry failure and constrained correction](../verification/verus/generic-source-registry-evidence.json): actual run53039949171/job164236819295 failed pre-solver after compiler and pinned verifier setup when the original function-name parser did not recognize the exact typed generic <S> negative declarations; ordinary dependent receipt absent. The two exact existing source families (473/9 and5/8 local prior evidence) have pinned path/source digest/parameter/names/primary spans and byte-exact prior raw logs checked by the strict synthetic parser. Generic fallback unchanged, missing/altered names/counts/paths/spans fail closed. Added complete extension inventory control. No new solver pass, actual aggregate pass or workflow change inferred from this registry correction.

[Historical complete countdown dispatcher frame, deterministic noninterrupting fuel model](../verification/wasm_countdown_dispatch_frame_evidence.json): actual175/0+175/3 exact executable client postconditions, same fixed recorded 626B body/four raw slots/hi/abstract store/remaining fuel checkpoints, source-derived invariant, seven schedule/layout controls. Independent no-output replay of old named source matched positive/negative proof digests and seven rejects each; no new ordinary guest. Actual asynchronous cancellation/time/native polling/host effects, new compiler and distinct mixed CFG remain unproved.

[Typed unary square-root relation projection](../verification/wasm_simd_float_sqrt_steps_evidence.json): actual433/0+433/6 strict, prior whole-square-root mathematical relation and generic unary frame, total permitted witness, exact deterministic/non-NaN uniqueness and ordinary alternatives, outside-proven-domain boundary. Newly admitted third exact generic-family path and raw logs checked by corrected registry; not part of the two earlier preflight-affected sources. No emitted/native/fuel claim. [Abstract narrow versioned whole-frame SSA](../verification/versioned-frame-math/receipt.json): actual10/0+10/6 strict, exact final all slot values including scratch and immutable version reads/upper bits/context; actual candidate must link to exact old emitted raw assignments, not merely Wasm opcodes. No actual emitter/F02 fuel-trap/native/IO/performance proof.

[Typed float width-conversion generic unary projection](../verification/wasm_simd_float_width_steps_evidence.json): actual465/0+465/6 strict, exact promote_low/demote_zero allowed results, deterministic/non-NaN uniqueness, ordinary alternatives, upper independence/zeros and abstract frame. Fourth exact generic-family raw receipt separately admitted, historical preflight receipt unchanged. [Abstract frozen SSA writeback](../verification/ssa-writeback-math/receipt.json): actual18/0+18/6 strict,10 prior exact imported proofs+8 incremental, conditional complete unique touched ordinal schedule, all final materialized slots (including scratch) exact, intermediate observation not identical; actual emitter/scheduler/fuel/IO/native/performance unproved.

[Exact real fold selector syntax unsupported](../verification/wasm_fold_fusion_arm_unsupported.json): pinned 245B production source arm, actual verifier reports unsupported let-expression condition; exit1/no summary, zero accepted proof and zero strict negatives executed. Prior annotation-only parser error retained. No alternate syntax, proof acceptance or runtime change; previously verified independent typed endpoint remains separate, actual F02 selector open.

[Mixed float scalar/vector lane mathematical projection](../verification/wasm_simd_float_scalar_steps_evidence.json): actual422/0+422/9 clean strict; initial420/2 nonlinear hint failure and first422/9 with unrelated recommendation rejected and retained. Exact raw-bit f32/f64 splat/extract/replace preserving NaN payload/sign and selected/unrelated lanes, mixed typed Int/Float/Vec abstract store/prefix/locals/pc, invalid shape/type/index. Mixed declaration-specific registry admits three plain and six generic negative proofs only by pinned digest, name/parameter/primary span and raw log. No references, native mixed frame, emitter, fuel or actual compiler proof.

[Mixed typed vector relation and two-step scalar-splat arithmetic composition](../verification/wasm_simd_mixed_relation_steps_evidence.json): actual430/0+430/9 strict, mixed Int/Float/Vec prefix and arbitrary abstract store preserved for 1–3 vectors, invalid/rejected/outside distinct, concrete source splat→vector arithmetic PC+2 and stack−1/exact result. Initial429/1 precondition failure and transport recovery preserved. Exact <S> family raw/spans pinned separately. No actual references/native/emitted/fuel refinement.

[F06 pinned Verus capability inventory](formal-verification.md#verus-capability-inventory): official pinned guide and Rust matrix inventory complete at recorded source scope (158 linked+28 unlinked, 100 ordinary Rust support rows; 14 exact receipt/source pairs). Actual Verus unsupported real selector remains explicit. Inventory completeness is not all-feature proof credit.

[Actual observed giant DuckDB opt-s terminal failure](verification-evidence/duckdb-constructors-opt-s-observed-actual-failure.json): exact run53031290339/job164208085997; fresh tiny 8/0, official build/link exit0 (5,025.491s, peak child RSS2,040,160KiB, target1,415,122,944B), verified ELF495,566,304B SHA1004ea02… launched successfully. Official child exit101, no signal/resource guard, wrapper exit1; unfiltered oracle summary6 passed/1 failed, one assert-equal marker and one panic. Six common named cases passed; the missing expected constructor comparison is a complement inference, not a directly parsed failed row. Exact assertion/site/values unknown, original raw SHA and diagnostic-only artifact metadata preserved; artifact contents not accessed. This is not an accepted official constructor or lifecycle result, and does not establish the older giant child's result.

[Mixed SIMD memory projection](../verification/wasm_simd_mixed_memory_steps_evidence.json): actual199/0+199/8 strict named rejections; exact prior independent SIMD source load/store/OOB semantics with mixed float/opaque prefix and locals. Exact digest-pinned generic <O> negative declaration family only, recorded raw source gates; first type-only failure kept. Opaque prefix is uninterpreted, not actual reference validation; native Instance/emitter/fuel not proven.

[Canonical touched-slot bitmap schedule](../verification/ssa-schedule-math/receipt.json): actual26/0+26/5, prior18 imported plus8 additional, exact source/receipt identities, equal mathematical final frame and order of touched slots only. Actual emitter, bitmap construction, I/O, native execution and performance not proved. Prior parse failure retained.

[F06 offline inventory integrity](verification-evidence/verus-capability-inventory-check.json): exact 286 rows and14 existing source/receipt pairs, 20 strict historical synthetic refusals (4 stale original-document inputs and16 metadata); independent current checkout checker14 and16 rejection replay successful. No new solver or ordinary proof credit.

[F36 complete source `copies` selector plan](verification-evidence/fold-copies-bounded-plan.md): exact pinned actual 2,194-byte production function, planned finite 49,152 programs and86,016 segment comparisons and five byte-bound negative variants, none executed. F35 distinct bounded historical fold-arm Kani job [53043059700](https://github.com/mkusaka/igata/actions/runs/53043059700) pending; the Verus syntax blocker remains unsupported. No actual selector proof, source adoption, arbitrary interruption/native/fuel proof or general compiler claim.

[Resolved typed mixed reference/SIMD memory](../verification/wasm_simd_mixed_typed_ref_steps_evidence.json): actual218/0+218/9 strict, existing199 memory+12 GC refs+7 observed additional. Declared reference/type validity premises, exact memory store/OOB/ref.test/cast behavior, same heap and identity; no actual allocation, validation, native dispatcher or fuel proof. [Finite resolved memory/ref chain](../verification/wasm_simd_resolved_ref_memory_chain_evidence.json): actual230/0+230/9 strict, exact accepted prefix and first failure index, actual accumulated Store and same heap at cast failure (not rollback to initial Store), concrete 16-byte write before null-to-nonnull cast failure. Earlier parse and 229/1 witness failures retained; independent source model only.

[Live DAG root-frame model](../verification/live-dag-math/receipt.json) actual5/0+5/5 strict and [constructive least dependency closure](../verification/closure-math/receipt.json) actual12/0+12/5 (five prior exact imported obligations, seven new): prior-only deps, rooted closure/minimality and final frozen frame conditional semantics. Actual extractor, scheduler, emitter, traps/fuel, native execution and performance not established.

[F36 inert whole-copies source material gate](verification-evidence/fold-copies-bounded-source-only.json): exact six derived sources and seven independent source/lock/marker/admissibility refusals replayed; zero ordinary/Kani. Future planned finite programs not run, no optimizer correctness claim.

[F35 structured-only actual terminal failure](verification-evidence/kani-fold-fusion-structured-actual-failure.json): run53044070231/job164250290789, pinned minimal toolchain, actual positive ordinary270 accepted, positive Kani child exit0 and metadata-after child exit0 (no guard), wrapper ValueError in metadata-after stage before any positive named Kani attestation; exact class cause not localized, three mutants unexecuted. No original raw publication, no artifact contents accessed, no proof/adoption claim. Separate [earlier full-public-raw path-gate failure](verification-evidence/kani-fold-fusion-arm-structured-plan/original-f35-actual-failure.json) remains historical.

[DuckDB staged oracle localization plan](verification-evidence/duckdb-constructor-phase-plan/README.md): exact public pinned oracle source, bounded eight phases and original-site numeric/shape/equality diagnostic proposal, unchanged original oracle required; five synthetic combinations and ten rejection controls only. Future exact test-only instrumentation/erasure and actual tiny independent contracts still required. Official failed assertion remains unknown; no giant retry.

[Finite resolved-ref/memory concatenation](../verification/wasm_simd_resolved_ref_memory_concat_evidence.json): actual236/0+236/7 with exactly matching terminal abort-count footer, explicit first failure index rebase, preserved prior successful Store and frame. Initial source path/macro type failures and wrapper misclassification retained; no new generic parser relaxation, native/validation/runtime/fuel not established.

[Abstract worklist DAG](../verification/worklist-dag-math/receipt.json) actual22/0+22/5 and [bounded abstract completion](../verification/bounded-completion-math/receipt.json) actual26/0+26/5, exact prior modules/digests, previous failed sources preserved, supplied finite trace and mathematical step bound only; actual Python extraction/scheduling/termination/native/performance not proved.

[Actual SSA eligibility census partial rejected](verification-evidence/actual-ssa-census-partial-rejected-receipt.json): run53044231215/job164250816875, distinct fresh pinned compilers, 27 valid A/B cells all complete tree parity including worker variants, two tiny controls passed; final invalid-control both child exit1 but exact diagnostic type/raw equality gate failed, original rollback unaccepted. All five full hypotheticals increase bytes (Mpy+1,426,736/QJS+1,129,147/Graphviz+910,302/SQLite+1,316,605/Lua+473,246; total+5,256,036; dead_versions0/add_nodes40909 unchanged). Narrow frozen-region density rejected; no actual projected output, runtime timing or source adoption. Exact compact public log retained, raw artifact metadata only.

[Two genuine reconstructed identity cross-pin controls](../verification/typed_store_cross_pin_evidence.json) exact byte-restored global and memory historical identity manifests accepted own pins, both opposite pins refused at identity.json before guest/proof/import access. No actual full original bundle, .vir/.rlib import, new verifier or whole compiler proof.

[Tiny staged-localization actual generation failure](verification-evidence/duckdb-tiny-staged-localization-actual-failure.json): run53047045747/job164260087848; fresh unchanged original exact native tiny8/0 child0/guardnone passed, new staged fixture generate exit1 guardnone with zero watched bytes and exact stderr digest. No new build or intended mutants executed. Failure cause unknown; pinned WAT imports/table/null/export/type/relocation static review does not identify raw failure. Separate prospective test-only original/relocation-only/table-target-only/indirect generation candidates with bounded stage/class/line/counter diagnostics, not a retry or giant cause.

[F35C finite diagnostic projection](verification-evidence/f35c-source-only-diagnostic/README.md): after unaccepted positive structured wrapper ValueError, source-only fixed failure substage/known reason and raw count projection synthetic 5 strict-parser refusals+7 substage exception controls. Existing 3 named assertions/9 named covers and raw withholding unchanged, no new actual Kani or acceptance.

F02-to-F03-to-F04 provenance must join the same compile key (whole Wasm bytes/features/options/compiler binary/tree and export body ordinal), validated typed pre/post IR and applied rule/actual planner/checkpoints/fuel, entire generated tree and exact body erasure, independent outcome/Store/trap/fuel relation, exported proof-metadata digest then source-free consumer; a missing edge is unjoined, not a failed semantics theorem. Existing same-run downstream chain already joins actual exact artifact to sealed export and consumer; older chain/typed-store/Kani records sharing WAT/part bytes but distinct compiler/runtime/semantics cannot be combined as one optimizer decision. No actual new instrumentation or native claim.

### Tiny generation-only localization of the additional fixture

The original eight-case tiny native observer remains accepted. The later additional combined fixture failed at generation; its private stderr was not recovered and no staged guest test ran. The retained exact WAT has a concrete static mismatch: four declared integer-hook parameters, five supplied i32 values, and one residual value after its declared single result is popped. The pinned host expects five parameters. This establishes the source defect, not an observed old stderr or the giant failure cause. The [six-case generation-only plan](verification-evidence/duckdb-tiny-generation-six-plan/README.md) uses the original historical valid WAT, isolated correct host arity/relocation/target/indirect controls and one exact four-argument mutation with a strict type-stack rejection. Synthetic parser and source-shape checks are not actual compiler/native outcomes. No production change or giant retry.

The first six-case generation workflow (53049163495 / job 164267025781) stopped at the fresh compiler build, child exit 101, resource guard clear, before any generation case. [Exact compact partial failure receipt](verification-evidence/duckdb-tiny-generation-six-actual-build-failure.json) preserves the observed facts and withheld raw digest. The initial setup omitted mold required by the pinned compiler configuration; the prior historical standard workflow installed and checked mold 2.30.0. A single setup-corrected qualification restores those prerequisites, exact config pin and bounded private build diagnostic category; all six cases, compiler build/generation argv and generation acceptance gates remain unchanged. The old actual compiler stderr/cause and giant assertion cause remain unknown. No guest build or native test.

### Retained fragment output-neutral generation diagnostic

The [retained-fragment plan](performance-data/retained-fragment-census-plan/README.md) is a new isolated measurement hypothesis, not the previously rejected i32 or SSA changes and not an implemented handoff. The exact immutable baseline b0321182 / tree 9ef45372 and reconstructed isolated observer tree 8e4ded7c (four files only) are bound to the original locked compiler, exact five workloads and distinct valid/invalid controls. Independent full mock 32/32 covered 60 synthetic generations / 30 pairs and 25 quantitative workload scopes with peak allocation 851,968 bytes in the separately approved small synthetic mode. Actual scope is one standard 30-minute runner, two fresh pinned release compilers, 50 workload and 10 control generation processes, complete tree parity and exact first-error/rollback/worker gates. The observation counts retained logical payload and capacities, not physical freeing, RSS or timing. No production change, guest execution, runtime or candidate adoption claim.

### Actual retained-fragment generation observation and strict source cuts

The [actual retained-fragment census receipt](verification-evidence/actual-retained-fragment-census-success-receipt.json) and [58 compact public records](verification-evidence/actual-retained-fragment-public-compact-log.txt) bind run 53050009045 / job 164269789086. The actual 60 generation processes, 30 paired cells, 27 valid complete-tree matches, two malformed-order/rollback controls and distinct unrelated-directory rejection all passed; OOM counters remained unchanged. The full-module auto policy (actual jobs4) recorded peak completed-payload capacities/maximum same-batch total minus largest single of MicroPython 2,475,884/2,315,306 B, QuickJS 3,544,500/2,914,676 B, Graphviz 1,913,690/1,741,194 B, SQLite 1,320,760/972,376 B and Lua 1,883,472/1,724,194 B. Lua's tracked inventory lower/upper peaks were 2,023,906/2,027,104 B. This supports a separately reviewed bounded private handoff hypothesis, not a measured physical freeing, RSS, timing, compiled runtime or adopted candidate. Exact output bytes remain unchanged; this does not close the long-phase source-density targets.

The [six-case generation-only success receipt](verification-evidence/duckdb-tiny-generation-six-actual-success.json) binds corrected setup run 53049687721 / job 164268736256: original, isolated host5, relocation, table-target, indirect generation all verified exact export bindings and tree identities; host4 rejected at offset 131 with zero generated files. No staged native test was performed in that run. The [corrected combined staged plan](verification-evidence/duckdb-tiny-localization-plan/README.md) adds only the missing fifth import parameter, pins the same historical APIs/compiler and preserves all original Rust assertions and strict four-case gate. A separate fresh original-eight native gate precedes the corrected staged positive and the three intended assertion controls. Earlier failed jobs and unknown old giant assertion cause remain distinct.

The [resolved mixed typed-reference extended load](../verification/wasm_simd_resolved_extended_load_evidence.json) actual 427/0 + 427/10 proof covers the selected 8-byte read at memory end (rather than 16), signed expansion, decoy-memory exclusion and exact mixed frame/heap/Store preservation, with invalid shape versus first out-of-bounds distinguished. The count includes 202+218 reused model obligations and seven increments; the prior failed425/1 is retained. The [raw registry evidence](../verification/verus/resolved-extended-registry-evidence.json) binds the ten exact named source spans and actual streams. Native typed-reference representation, validation, actual compiler translation and fuel remain unproved.

The [conditional waiter useful-service rank proof](../verification/tla/wait_notify_rank_evidence.json) actual169/0 +169/5 includes 145 unchanged official Verus-TLA obligations,18 unchanged wait-model obligations and six new proofs, with prior failed167/2 and exact raw controls. Under explicit useful same-address positive-low-word notification progress and ready-poll fairness assumptions, the rank forces progress into Ready or Returned and then Returned; this does not establish native notification occurrence, OS/thread scheduling, atomics, real clock/deadline behavior or an unconditional Woken result. The new dedicated offline [runner](../verification/tla/verify_wait_notify_rank.py) is registered in the existing aggregate with exact source/tool/wrapper pins, only the specific inherited note blocks and five target posts; its offline recorded raw replay/25 adverse controls passed. Fresh aggregate solver replay is separately pending, not inferred from the recorded proof.

Proof separation is not a performance benchmark. The checked historical ordinary consumers have no proof-code dependency; that is not a measured universal zero-cost timing delta or all-profile binary equality. A future sidecar-on/off native comparison must hold compiler, Wasm, complete ordinary generated tree, features, lock, linker/target, profile and relative paths fixed and compare exact reproducible binary or machine text and relocations; debug/build IDs alone are not runtime instruction differences. No additional such comparison was run.

## 2027-01-02 JST: ordinary CI toolchain and separate verification results

- On `bc8b9db3`, [ordinary push CI](https://github.com/mkusaka/igata/actions/runs/53124683629) finished with all 11 jobs successful, including the [aggregate identity gate](https://github.com/mkusaka/igata/actions/runs/53124683629/job/164518150346). This was **before** the CI pin; it does not establish the exact rolling compiler version or prove the pin passes. The seven ordinary CI setups formerly selecting `stable` now request Rust `1.101.0`. The binding-ABI job already selected this version. No local toolchain setting or gate has been changed.
- The [standalone resolved-loop Mix proof job](https://github.com/mkusaka/igata/actions/runs/53112316738/job/164468784073) failed: the positive invocation exited 1 before its output qualified for the strict proof-result parser; the negative run did not execute. No proof credit or specific solver-failure cause is established.
- The [finite-product Kani acquisition job](https://github.com/mkusaka/igata/actions/runs/53124683617/job/164507572466) stopped in Python identity preflight (`python_identity_attribute_absent`, `zlib`, `attribute`). The asset was not fetched, installed, or verified by Kani. This is a tooling blocker, not a counterexample or a proof.

## Worker reply: isolated Loom model source

The [worker reply model](../verification/loom-reply/) adds source for four positive
cases and three intentional negative controls around completion and polling.
This is **unverified**: no build, schedule exploration, or intended negative
rejection is recorded here. It does not change ordinary runtime code, prove a
whole compiler pass, or establish equivalence of any generated Rust artifact.

## 2027-01-02 JST: worker reply execution and Preview2 wall-clock tests

- The [first dedicated worker-reply run](https://github.com/mkusaka/igata/actions/runs/53196600573) failed before any job started. After moving the cancellation check into step conditions, [the next run](https://github.com/mkusaka/igata/actions/runs/53196967606) started both guarded jobs. Both stopped at isolated Rust installation (exit 1), before any Loom case ran. The aggregate failed. **None of the four positive or three negative cases ran. No verification credit.** The install cause is not established.
- [Direct-host fixture](https://github.com/mkusaka/igata/commit/5bea4060711cc7893c0bab294644a7e2c933fe77bbd972d7cb291020483f7466) defines checks for absent hooks, 1 ns resolution without sampling, and wall-clock samples including second rollover, `u64::MAX`, and a subsequent earlier reading. The [guest ABI test](https://github.com/mkusaka/igata/commit/cda021df591c45fab87953a0a5ea3c62fc87b619497c24597c2c02f7c939d86b) is designed to exercise the versioned interface with a generated component, two absent-hook traps on fresh instances, and a mock-backed datetime in a guest return area (u64 seconds and u32 nanoseconds). Both tests are integrated, not formal proofs. Neither uses the OS clock as a source of WASI time.
- [Linux musl](https://github.com/mkusaka/igata/actions/runs/53197941817) and [Windows native](https://github.com/mkusaka/igata/actions/runs/53197941845) succeeded on `5bea4060` for their existing selected suites, which do **not** run the new component fixture. The dedicated WIT-enabled component step of [ordinary CI on `cda021df`](https://github.com/mkusaka/igata/actions/runs/53198511323) covers both new tests. At 06:02 JST that run was queued, and the prior [ordinary run on `5bea4060`](https://github.com/mkusaka/igata/actions/runs/53197941778) had been cancelled. No local run or guest execution result is claimed by this entry.

The new [wide-arithmetic ordinary regression](../tests/proposals.rs) is designed to run the actual generated Rust for `i64.add128` and `i64.sub128` on 256 four-limb combinations per operation. Its reference computes carry/borrow in u64 words; it also checks a live stack value and a reloaded local. These are planned finite examples, not 512 observed passes or a proof. The separate [pure mathematical projection drafts](verification-evidence/pure-math-wide-integer-plan/) have no accepted verifier result here.

## 2027-01-02 JST: wide arithmetic and rotate execution status

- [Widening multiply guest regression](https://github.com/mkusaka/igata/commit/4dbfedda74fd8fe888b0351cd46c26f3c58f535e5aa383520e0af58bce6720f3) adds 100 input pairs for each signed and unsigned multiply. Its reference uses 16-bit limbs rather than the compiler's product expression; it checks the result words, a live stack prefix, and a reloaded local. The [standalone multiply projection](verification-evidence/pure-math-wide-mul-plan/) and [add/sub qualification materials](verification-evidence/pure-math-wide-integer-outer-plan/) remain inactive. No new solver success, expected rejection, or generated-Rust proof is recorded.
- [Rotate regressions on `665f787d`](https://github.com/mkusaka/igata/commit/665f787d009d93f1fa75bdce318be2efe1dbf8142885034bb52bbe51b4604100) cover all masked counts of i32/i64 in both directions using three encodings (576 differential cases), plus 56 overlapping unaligned load/store cases and eight one-byte-out-of-bounds traps. The [differential test](../tests/differential.rs) checks native guest output against a V8 Wasm result and a per-bit reference. The [memory test](../tests/rotate_memory.rs) checks the whole page on success and after each trap. These are implemented test cases, not observed passes.
- The ordinary runs on [`cda021df`](https://github.com/mkusaka/igata/actions/runs/53198511323), [`d0cb8708`](https://github.com/mkusaka/igata/actions/runs/53199384740), and [`4dbfedda`](https://github.com/mkusaka/igata/actions/runs/53199957275) ended cancelled. A cancelled workflow does not establish which guest tests ran. The next [ordinary run on `ba26b565`](https://github.com/mkusaka/igata/actions/runs/53200318199) ended with its ten child jobs cancelled and aggregate failed; no new test step result was observed. The [ordinary run on the rotate test commit](https://github.com/mkusaka/igata/actions/runs/53200684376) had four jobs in progress and six queued at this observation, with `verify-core` still queued. No local execution is claimed.

## 2027-01-02 JST: standalone add/sub manual qualification source

The [qualification workflow](../.github/workflows/verification-wide-integer-addsub.yml) has only a manual dispatch trigger, with its required actual input defaulting to false. The separately reviewed entrypoint cleanup removes only the extra empty negative-crate main, preserving the four exact false postconditions and strict positive/negative accounting. The positive source, bounds, capture/resource gates, and verifier exit/diagnostic acceptance remain unchanged. The [exact materials](verification-evidence/pure-math-wide-integer-plan/) and [independent outer gate](verification-evidence/pure-math-wide-integer-outer-plan/) document the accepted source pins and prospective evidence. No verifier has run for this scope, no manual dispatch has been initiated, and an authorized dispatch control is still needed. No proof or runtime credit is claimed by publishing these materials.

## 2027-01-02 JST: complete ordinary execution on 69e5a517

[Ordinary push run 53201529938](https://github.com/mkusaka/igata/actions/runs/53201529938) completed successfully on the exact source revision [69e5a517](https://github.com/mkusaka/igata/commit/69e5a51771a0f514ec62baf9db2da21d39e879ef20884dbe7ff39273275a36f3). All eleven jobs succeeded. The [core job](https://github.com/mkusaka/igata/actions/runs/53201529938/job/164749688243) completed formatting, Clippy, the default all-targets and release tests, the separately selected native-SIMD and WIT suites, the WASIp2 command script, and the locked add/handles/wat recipe steps. Its two identity rechecks succeeded. Thus the ordinary tests selecting the earlier new wide add/sub (512 input combinations), wide signed/unsigned multiply (200), rotate differential (576), and overlapping-memory/trap (56/8) source-defined examples completed in both default and release outer test suites. The separate WIT-enabled step selecting the two wall-clock additions also completed, including the explicit mock and guest ABI record tests. These counts describe the integrated test-case inventories reached by the successful selected suites, not a newly collected per-case transcript or a proof. The newly proposed FP16 midpoint and Preview2 random byte-list cases below were not in that revision.

The [spec job](https://github.com/mkusaka/igata/actions/runs/53201529938/job/164749688515) passed the full input-scope guard, pinned spec script, and both identity rechecks. The unchanged default script enables the pinned totals check: exactly 330 scripts, at least 60,160 invocations, at least 6,397 negative cases, and the per-script unsupported-directive assertion of zero. These are enforced scope and count boundaries on the successful job, not separately observed exact invocation/negative totals beyond their minima. The final [aggregate verify job](https://github.com/mkusaka/igata/actions/runs/53201529938/job/164761576097) accepted the required ordinary jobs and consistent source/toolchain identities in step 3, with its cancellation guards skipped as expected. These successful results belong to that exact head and ordinary workflow, not a fresh formal proof, a complete compiler theorem, or the subsequent test-source revision. No local execution is claimed.

## 2027-01-02 JST: additional ordinary regression and formal inventory source

- The FP16 additions in [the ordinary test](../tests/half.rs) and [generated guest driver](../tests/fixtures/half.in) each specify 190,464 cases across the 31,743 intervals between adjacent nonnegative finite half values and the additional overflow midpoint interval, with lower/midpoint/upper representable neighbors and both signs. The host checks binary64 narrowing; the existing generated guest checks binary32-to-half store bytes and widened load bits, after poisoning both destination bytes and while preserving neighboring guard bytes. The guest uses one fresh instance and the existing build flow. Static source accounting is six metered guest-body operations per call (1,142,784 for the matrix, versus default 100,000,000 fuel); this is not observed total native fuel, elapsed time or CI completion. These new tests are unrun at publication, not observed passes or a formal proof.
- The [new Preview2 random byte-list ABI regression](../tests/component.rs) specifies six small positive lengths (0, 1, 7, 8, 9, 17), two missing-provider cases, a refusing provider, and a length one byte over the current 16 MiB host limit. It checks the lowered guest memory32 return descriptor, independently expected byte list, allocation and provider counts, and neighboring guards. A deterministic explicit test callback supplies bytes; there is no ambient entropy or new capability. The over-limit case is designed to reject before callback/guest allocation. The host-source ordering places the limit check before host allocation; this is static review, not measured heap behavior. The new guest component and assertions have not been executed at publication.

[Independent FP16 widening bits and finite dyadic mathematics](verification-evidence/pure-math-fp16-widen-plan/) (11 named proof functions, five intended negatives), [unsigned flexible-vector i32/i64 saturating add/sub and lane noninterference](verification-evidence/pure-math-flex-unsigned-saturation-plan/) (14 named proof functions, four intended negatives), and [rotate per-bit origin, inverse and composition](verification-evidence/pure-math-rotate-origin-plan/) (13 named proof functions, five intended negatives) are independent inert source drafts, not compiled or verified. Positive solver counts and actual negative diagnoses are unobserved; proof credit is zero. FP16 narrowing, native floating-point execution, actual generated arithmetic/rotation, SIMD runtime/validation/fuel and full compiler refinement remain unproved by these drafts. Ordinary regression fixtures and prior narrower source proofs remain separately recorded.

The [Verus library surface delta](verification-evidence/verus-vstd-surface-delta.md) corrects a source census omission (159 distinct linked guide pages, 28 unlinked outline entries, 100 Rust support-matrix rows; the previous 158-link historical inventory and receipt remain unchanged) and classifies public vstd modules and extensions without treating support as proof. The [additional formal-method coverage delta](verification-evidence/non-verus-formal-method-coverage-delta-2027-01-02.md) separates exact historical Loom, Kani, and Verus-TLA scoped outcomes from unexecuted or blocked cases. The [proof-stage coverage audit](verification-evidence/verus-proof-coverage-stage-audit-2027-01-02.md) separates 71 observed historical guide rows and 38 Rust-matrix rows into independent source mathematics, actual emitted fragment proofs and exact helper contracts, with downstream consumption separately scoped. These are catalog dispositions, not distinct proof counts. None of these audits provides new prover results, native refinement or a completion claim.

## 2027-01-02 JST: completed ordinary execution on 1a3e144e

The [ordinary push run 53205639854](https://github.com/mkusaka/igata/actions/runs/53205639854) completed successfully on the exact [1a3e144e](https://github.com/mkusaka/igata/commit/1a3e144e82fab2b613466b7373b3972f96b0a3ea70c916ebcb180cd502da0b17) revision, with all eleven jobs successful. Its [core job 164762593128](https://github.com/mkusaka/igata/actions/runs/53205639854/job/164762593128) completed the default all-targets and release outer suites selecting `tests/half.rs`. This covers the source-defined 190,464 binary64 host checks and 190,464 binary32 generated-guest calls per selected suite, including poisoned destination bytes, widened returned bits and adjacent guards. The nested half guest uses its existing default Cargo profile even in the outer release suite. The WIT-enabled step 12 succeeded with the generated Preview2 random byte-list test selected: six small successful explicit mock lengths and four missing-provider/refused/over-limit cases in fresh instances. These are successful selected suite and test-source inventories, not separately observed per-case transcripts, isolated runtime benchmarks, measured host allocation footprint, real entropy quality, or formal proof. The limit check before host allocation is independently reviewed source ordering; missing/refused bounded calls are not claimed allocation-free. Native-SIMD, the WASIp2 command, recipes add/handles/wat, and both core source/toolchain identity rechecks also succeeded.

The [spec job 164762593192](https://github.com/mkusaka/igata/actions/runs/53205639854/job/164762593192) completed its full input-scope check, pinned script and both identity rechecks. The enforced default test totals are exactly 330 scripts, at least 60,160 invocations, at least 6,397 negative cases, and zero unsupported directives per script. These are accepted scope and lower-bound counts, not a newly collected exact invocation/negative transcript beyond the minima. The final [aggregate job 164773698297](https://github.com/mkusaka/igata/actions/runs/53205639854/job/164773698297) accepted all required ordinary jobs and consistent source/toolchain identities in step 3; cancellation guards were skipped as expected.

The [Linux musl run 53205639955](https://github.com/mkusaka/igata/actions/runs/53205639955) and [Windows native run 53205639832](https://github.com/mkusaka/igata/actions/runs/53205639832) succeeded for that head (one Linux job and two Windows native jobs). Their existing selectors do not run the new FP16 midpoint or WIT random byte-list fixtures; these platform passes do not establish execution of those cases. The accepted ordinary/provider results do not add verification credit for the inert proof proposals or a general compiler/native/consumer theorem. No local execution is claimed.

## 2027-01-02 JST: additional ordinary regression source

- The [monotonic-clock scalar ABI test](../tests/component.rs) adds nine non-decreasing mock readings, including equal values and both signs of the raw i64 carrier, as full unsigned u64 results. It checks that resolution does not sample the clock, that each now call samples exactly once with the monotonic selector, and that missing callbacks are denied on fresh instances. It uses no ambient clock as a WASI source and is not a proof of real-time progress.
- The default-terminal checks in the [host fixture](../tests/fixtures/component.in) request the three terminal getter interfaces directly and expect absent options, while the [ordinary Rust WASIp2 command](../tests/guests/preview2.rs) checks that stdin/out/err are not terminals. The Rust standard-library test observes its command-facing result; it does not establish that the compiled program emitted three particular WASI imports or that a native terminal operation occurred. No terminal or network capability is enabled.
- The [flexible-vector driver](../tests/fixtures/flex_table.in) adds 432 distinct operation/input-vector cases per existing text and binary fixture driver for unsigned i32/i64 saturating addition and subtraction. Every lane receives all 36 ordered pairs of six boundary digits; other lanes contain off-grid values. The oracle uses widened integer arithmetic and an independently packed little-endian byte array. The existing test inventory and generated guest build commands are unchanged. This is additional ordinary test material, not a native SIMD/lowering/fuel proof or an observed throughput result.

The [ARM64 ordinary workflow](../.github/workflows/arm64.yml) also fixes its Rustup default declaration to 1.101.0, leaving its existing `rustc -Vv`, aarch64/NEON checks and locked selected tests unchanged. This is an intended fixed declaration, not an observed installation, verified binary/full-toolchain identity, or a claim that all other workflows/platforms are pinned.

These new source cases have not yet executed at publication. The previous ordinary proof/source evidence and the no-proof-credit status of the inert candidate proofs remain distinct.

## 2027-01-02 JST: ordinary and native-platform evidence on d0bcdf46

The [ordinary push run 53209481144](https://github.com/mkusaka/igata/actions/runs/53209481144) completed successfully with all eleven jobs on the exact [d0bcdf46](https://github.com/mkusaka/igata/commit/d0bcdf46040df5b8152b162aff18e54226c89232cdc01571513f681e4e199d70) revision. Its [core job 164774786484](https://github.com/mkusaka/igata/actions/runs/53209481144/job/164774786484) completed the default all-targets, separately selected native-SIMD, and release outer suites. Across these three selected suites, each text and binary flexible-vector driver includes the new 432 distinct unsigned lane saturation cases (2,592 source-defined calls in six driver executions). The fixtures use their existing nested guest Cargo profile. The previously added FP16 midpoint checks and generated guest also remain selected in the default and release outer suites; the nested FP16 guest uses its default Cargo profile even in the release outer suite. These counts describe the selected source-defined test inventories, not individually collected call logs, measured inner release execution or a proof. The core job completed successfully, including the add, handles and WAT recipe steps and both source/toolchain identity rechecks. The WIT-enabled step 12 succeeded with the monotonic-clock full u64 mock ABI test (nine non-decreasing readings, absent-hook controls and resolution without sampling) and direct default-terminal getter tests selected. The WASIp2 command step 13 also succeeded, including the three Rust command-facing false terminal assertions. This does not prove the exact standard-library import paths, actual wall/monotonic time or terminal operations, real host progress, or compiler/runtime equivalence.

The [ARM64 run 53209481165](https://github.com/mkusaka/igata/actions/runs/53209481165), [Linux musl run 53209481181](https://github.com/mkusaka/igata/actions/runs/53209481181), and [Windows native run 53209481191](https://github.com/mkusaka/igata/actions/runs/53209481191) completed successfully on this same head (two ARM64 jobs, one musl job and two Windows jobs). Their selected flexible-vector suites include two existing generated text/binary fixture drivers each, giving 4,320 new source-defined call cases across the five selected jobs. They do not select the new WIT monotonic/terminal cases or Rust WASIp2 command, and are not broader proof of native SIMD, all platforms or WASI. Both ARM64 jobs completed the updated fixed Rustup declaration and existing architecture/NEON checks before their selected tests; a separately observed exact compiler version, full binary/toolchain identity or all-platform fixed toolchain is not claimed by these results.

The [spec job 164774786579](https://github.com/mkusaka/igata/actions/runs/53209481144/job/164774786579) passed the full input-scope check, pinned spec script and both source/toolchain rechecks. The enforced default totals are exactly 330 scripts, at least 60,160 invocations and at least 6,397 negative cases, with zero unsupported directives per script. These are accepted scope and lower-bound counts, not a separately read exact invocation or negative-case transcript beyond the minima. The final [aggregate job 164786380393](https://github.com/mkusaka/igata/actions/runs/53209481144/job/164786380393) accepted required ordinary jobs and consistent source/toolchain identities in step 3. No local run or new formal proof is claimed.

## 2027-01-02 JST: further capability inventory and default network-denial source

The additional [Preview2 host fixture](../tests/fixtures/component.in) is designed to check that a fresh default host rejects the versioned `wasi:sockets/instance-network` resource acquisition with `UnknownImport`. This is one direct canonical host-call test, not a generated guest socket ABI test, an actual native network operation or full Preview2 socket coverage. No network provider or authority is introduced, and the new assertion is unexecuted at publication.

The [named vstd API scope](verification-evidence/verus-vstd-named-api-scope-delta.md), [Verus-TLA scope census](verification-evidence/verus-tla-capability-scope-delta.md), and [Kani/Loom capability scope](verification-evidence/kani-loom-capability-scope-delta.md) classify additional pinned upstream APIs, model boundaries and trust assumptions against existing scoped public evidence. The TLA lexical declaration census is not a proof count; the historical upstream proof receipt is library-only. The vstd finite/infinite and upstream axiom boundaries are explicit. Kani's bounded sequential analysis and Loom's modeled concurrency, including compile-only or non-time-modeling synchronization limitations, are not native whole-runtime correctness. Observed source capability or named API availability is not an accepted user proof obligation. These additions are audits, not new execution, compiler transformation proof, emitted artifact verification or downstream proof reuse. New proof credit remains zero.

## 2027-01-02 JST: ordinary scope for the default network-denial revision

The [ordinary push run 53213420391](https://github.com/mkusaka/igata/actions/runs/53213420391) completed successfully with all 11 ordinary jobs on the exact [65d516ce](https://github.com/mkusaka/igata/commit/65d516ce4eea7b75d12755208dfd2fe96b4774bd3de17b6570f92721bc637aec) revision. Its [core job 164787290288](https://github.com/mkusaka/igata/actions/runs/53213420391/job/164787290288) completed default all-targets, native-SIMD, WIT-enabled component and WASIp2 command steps. The WIT command selects the existing generated-component fixture driver containing the new direct host assertion: a fresh default Preview2 host denies the no-argument `wasi:sockets/instance-network@0.2.3` canonical request with `UnknownImport`. This establishes the selected direct-host test scope, not a generated guest socket ABI invocation, acquired network resource, native networking or complete socket support. The command and earlier tests remain separate scope; no new network capability is granted. The release command, three recipe checks (add, handles and WAT), and both source/toolchain rechecks also completed successfully in that same job. The existing accumulated FP16 host and guest matrices (190,464 source-defined boundary cases each, selected by the default/release outer suites; the nested generated guest build uses its existing development profile), and flexible-vector saturation matrices (432 source-defined boundary cases per text/binary driver, selected by the default/native-SIMD/release commands, six driver executions) continue to be covered by the successful enclosing commands. That is a source-defined selection count, not a newly observed per-case transcript, wall-clock measurement or proof of floating-point or SIMD implementation equivalence.

The [specification job 164787290382](https://github.com/mkusaka/igata/actions/runs/53213420391/job/164787290382) completed its specification-corpus test step successfully. The pinned source requires exactly 330 scripts, at least 60,160 invocations and at least 6,397 negative cases, with unsupported cases equal to zero. Counts above the enforced minima are not independently observed. The full input-scope and both identity rechecks passed as well. The [aggregate job 164798047959](https://github.com/mkusaka/igata/actions/runs/53213420391/job/164798047959) completed its mandatory exact ordinary job and source/toolchain consistency gate successfully (step 3; cancellation-only steps 2 and 4 skipped).

The separate [Linux musl run 53213420541](https://github.com/mkusaka/igata/actions/runs/53213420541) and [Windows native run 53213420501](https://github.com/mkusaka/igata/actions/runs/53213420501) also succeeded on that exact revision, one musl job and two native Windows jobs. They select the existing flexible-vector text/binary matrix drivers (six driver executions of the 432 added source-defined boundary cases), not the new direct-host network assertion or the FP16 guest matrix. No fresh ARM64 run was triggered by this revision. These successful selected platform suites are not evidence of a new WIT/guest socket/native network test or complete platform coverage.

The three additional public capability inventories are source audits, not verifier results. Ordinary execution does not add formal proof credit for them or discharge the existing compiler/native/consumer obligations.

## 2027-01-02 JST: initial-cwd ABI test source and per-interface inventory

The new [generated initial-cwd component regression](../tests/component.rs) is designed to test the stable absent `option<string>` result for two explicitly configured fresh hosts, each captured twice. It poisons the memory32 result tag before every capture and checks the returned None discriminator/value, neighboring guards, and exact no-argument host call trace. The allocator in the guest traps if a string payload allocation is attempted. The populated configuration has explicit mock arguments, a `PWD` environment value and an in-memory read-only virtual mount; it neither consults nor grants ambient/native filesystem access. The test does not establish a present-string path, native current-directory behavior, general Canonical ABI equivalence or actual allocation measurement. It is a new test source, unexecuted at publication.

The [updated 26-interface W03 evidence scope delta](verification-evidence/w03-direct-interface-scope-delta.md) distinguishes selected ordinary guest/host evidence, source-only classifications, unsupported interface boundaries and no-grant defaults. The stable declaration count is not a conformance percentage. New proof credit remains zero.

## 2027-01-02 JST: initial-cwd actual guest regression and isolated formal attempt

The [ordinary run 53217133074](https://github.com/mkusaka/igata/actions/runs/53217133074) on exact [a6e0e169](https://github.com/mkusaka/igata/commit/a6e0e169cda9d7b43a1df3c17334dd55c1208c287135c00148c7e9e7e235f42e) completed all eleven jobs, including the strict [aggregate step 3](https://github.com/mkusaka/igata/actions/runs/53217133074/job/164807500918). Its WIT step 12 selected the new unignored initial-cwd generated guest test described above. The two fresh host configurations and two captures per configuration check the absent option tag/value, neighboring guards and exact versioned no-argument call trace; the guest allocator traps if asked to allocate a string payload. This is selected ordinary execution evidence for the absent branch, not a present-string, native cwd, allocation measurement or general Canonical ABI proof. The source-defined four captures are not a separately observed raw call transcript.

The [manual add/sub Verus run 53261285829](https://github.com/mkusaka/igata/actions/runs/53261285829) was dispatched on that exact head, attempt 1, and completed with failure. In [job 164940688497](https://github.com/mkusaka/igata/actions/runs/53261285829/job/164940688497), steps 2–5 (physical-guard admission, reviewed material checkout, monitor gate and pinned baseline checkout) succeeded, step 6 (run the independently admitted material) failed, step 7 (independent compact P/N, marker and monitor gate) was skipped, and step 8 cleanup succeeded. Neither the input value nor a complete compact attestation is independently observed from these job summaries. The individual prover stages, diagnosis, positive/negative outcomes, counts and cause of failure remain unknown. No acceptance, retry or new proof credit follows; this qualification would cover only the independent pure add/sub source projection, not generated Rust or full compiler refinement.

## 2027-01-02 JST: standard toolchain instructions and two ordinary regressions

[26f0452c](https://github.com/mkusaka/igata/commit/26f0452c59a56519a03e0654d531ec38130d56cb6632b6ac5d62f607e340cbe7) documents the ordinary CI's Rust 1.101.0 as the recommended quickstart, including the nested Cargo toolchain for the `run` command. It retains optional local Ohm usage without changing local or default settings, and makes no minimum-supported-version claim. The quickstart commands were not newly executed. Its [ordinary run 53261904177](https://github.com/mkusaka/igata/actions/runs/53261904177) was cancelled, not accepted.

[ee570e36](https://github.com/mkusaka/igata/commit/ee570e36ac652a7aa8d4649b50a086f6f7a2f79d5864a89cdf5b075b3275ca7e) adds 972 source-defined ordered signed i32/i64 saturation cases in each existing text/binary flexible-vector test driver, using signed mathematical clipping and independent little-endian packing, and one standard UTF-8 name-section CLI inspect regression with four exact module/function name lines. Its [ordinary run 53262032015](https://github.com/mkusaka/igata/actions/runs/53262032015) had a core format-check failure at [step 8](https://github.com/mkusaka/igata/actions/runs/53262032015/job/164944809105); subsequent core tests and rechecks skipped, and the run was later cancelled. The independently successful [Linux musl 53262032090](https://github.com/mkusaka/igata/actions/runs/53262032090) and [Windows native 53262032061](https://github.com/mkusaka/igata/actions/runs/53262032061) are separate exact-head evidence from that same revision: three jobs, six selected flexible-vector driver executions, or 5,832 source-defined added cases. They did not select the CLI metadata regression.

[9c275f03](https://github.com/mkusaka/igata/commit/9c275f03cfd979f8a0e76c7c043b4171c9332a97796003f6832efa72b4cc0bf7) corrects only the formatting of the new metadata test's iterator chain. The previous exact formatter diagnostic was not independently observed; the fresh [ordinary run 53264233455](https://github.com/mkusaka/igata/actions/runs/53264233455) completed all eleven jobs successfully on this revision, with [core 164953343653](https://github.com/mkusaka/igata/actions/runs/53264233455/job/164953343653) steps 8–19 green (format, Clippy, default, native-SIMD, WIT, WASIp2, release, three recipes and both identity rechecks). The new metadata test is selected by default and release, and the unchanged signed fixture by default, native-SIMD and release (two generated drivers in each suite, six driver executions of 972 cases). These are source-defined selected counts, not independent raw per-case measurements; the generated guest retains its existing nested Cargo development profile. The [spec job 164953343710](https://github.com/mkusaka/igata/actions/runs/53264233455/job/164953343710) passed full input scope, corpus script and both rechecks: exactly 330 scripts, at least 60,160 invocations and at least 6,397 negatives, unsupported zero per script under the pinned gates. Exact observed totals above minima are not available here. [Aggregate 164971118602](https://github.com/mkusaka/igata/actions/runs/53264233455/job/164971118602) passed its required exact ordinary job and source/toolchain consistency gate (step 3; cancellation-only guards skipped). No fresh platform workflow was selected by the whitespace-only correction; prior platform evidence above remains bound to ee570e36.

These completed ordinary tests are distinct from the failed manual qualification. They do not establish formal proof of complete independent Wasm semantics, all transformations and their composition, equivalence of every emitted Rust artifact including state/fuel/traps, or reusable automatically generated downstream contracts for all supported inputs. Complementary tool and full compiler/native/runtime acceptance remains incomplete. No new formal proof credit is added by this ordinary evidence.

## 2027-01-02 JST: CLI help contract and parser diagnostics

The new help regression in [44e352bc](https://github.com/mkusaka/igata/commit/44e352bcbe55bbfefa5cfecd3620871cd5b2870bb43fc4245f467510d0632dae) ran under the successful default and release commands of its [ordinary run 53272411879](https://github.com/mkusaka/igata/actions/runs/53272411879), attempt 1. All eleven jobs completed successfully, including [core 164976720592](https://github.com/mkusaka/igata/actions/runs/53272411879/job/164976720592) steps 8–19, [spec 164976720604](https://github.com/mkusaka/igata/actions/runs/53272411879/job/164976720604) steps 8–11 (the same pinned full corpus and strict minima above), and [aggregate 164997657847](https://github.com/mkusaka/igata/actions/runs/53272411879/job/164997657847) step 3. Each selected help test invokes the executable without arguments and with three help aliases, requiring identical UTF-8 stdout, successful status, empty stderr, the 19 public command names and four feature annotations. Two selected executions of the same test imply eight source-defined help-only invocations; no advertised subcommands are executed and no separate raw call transcript or general CLI proof is claimed. The preceding ledger-only run 53272256988 was cancelled; no new platform workflow or formal proof result was established by this revision.

A second CLI regression adds four separate early parser-error cases: missing module argument for inspect and reflect, and an unsupported flag or repeated `--esm` flags for reflect. Each requires status 1, empty stdout and the one exact diagnostic line. The rejected arguments return before module reading, generation or guest execution; the existing successful help regression remains unchanged. This is new ordinary test source, unexecuted at publication, not an actual parser result or formal proof.
