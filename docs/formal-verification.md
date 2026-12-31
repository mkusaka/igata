# Formal verification — scope and evidence

Igata's generated Rust is a verification target, not its own specification.
This page inventories tools and proof obligations. A discharged proof is
different from a test, a supported syntax feature, an assumed contract, or a
successful compile. A timeout, unproven obligation, unsupported construct,
unverified runtime boundary, or vacuously strengthened precondition is not a
pass. Run proofs alongside tests; keep separate results and treat regressions
in proved properties as failures.

## Two independent obligations

1. **Compiler correctness:** define Wasm semantics independently of the
   implementation, prove each lowering/optimization rule with its domain and
   side conditions, and establish composition/refinement. Observables include
   values, memory, globals, traps, ordering, and Igata's separate metering
   contract (fuel and external interruption observations). Wasm core itself
   does not define fuel. A theorem about selected rules is not a theorem of
   the complete compiler.
2. **Translation verification and reusable proof emission:** generate
   contracts, invariants, and calls to verified lemmas from the input
   instructions/types/control flow and the exact emitted Rust. Verify the
   executable bodies, not an independent rewrite of those bodies. Bind the
   input, compiler artifact, generated source, annotations, independent
   semantics, and prover identity by digest. A proof-aware consumer should be
   able to verify its own use of the generated API with exported contracts.
   Ordinary Cargo retains the normal dependency-free generated crate.

## First executable cut: the optimizer chain

`verification/verify_chain.py` selects the canonical `chain` function in
`tests/optimizer.rs`, regenerates it with the supplied compiler binary, and
fails closed if the supported source shape or emitted signatures do not
match. The generated leaf and dispatcher function **bodies are copied
unchanged** into a separate Verus overlay. Only proof signatures, contracts,
and a proof-only model are added. The independent operand-stack semantics and
metering theorems are in `verification/wasm_semantics.rs`.

The selected chain is an i32 identity across the complete 32-bit domain
(after decoding the raw u64 slot). The source and generated leaf preserve
the declared state. The emitted dispatcher verifies stack-size and entry-PC
traps, the first fuel charge of nine and final charge of one, the successful
result, partial scratch-slot changes on final fuel failure, and frame
conditions for memory/globals and the high slots **under a verified
no-interruption Runtime model**. The wrapper relates this result to the
independent typed Wasm evaluators. In the real Runtime, cancellation and
wall-clock sampling occur through host/library operations; the refinement of
that native Runtime wrapper (including concurrency and scheduler assumptions)
is not yet proved. This cut does not prove all Wasm operations, arbitrary
CFGs, host behavior, the whole compiler, or a general downstream proof API.

The negative verifier controls change only the proof copy of the emitted
value expression or fuel count and must fail the intended postcondition. The runner
requires Verus `--no-cheating`, exactly one failed proof function for each
negative and the expected function in its diagnostic; all other obligations
must pass. The updated specification run is recorded separately in
`verification/chain_no_cheating_evidence.json`.
The normal emitted crate and manifest are checked unchanged. Ordinary
consumer testing independently uses the real generated Runtime, not the
model. That test is not a replacement for Runtime refinement.

### Reproduce the cut

Pin the [official Verus release and compatible Rust toolchain](https://github.com/verus-lang/verus/blob/main/INSTALL.md).
The initial run used Verus `0.2026.12.27.fb52791` (release) and Rust
`1.100.1-x86_64-unknown-linux-gnu`. Keep this toolchain and proof build output
separate from the ordinary Rust installation and Cargo targets.

```sh
# Build the compiler with normal Cargo first, then:
python3 verification/verify_chain.py --igata-bin /path/to/igata \
  --verus /path/to/verus --output /path/to/new-proof-output
# Switch back to the ordinary Cargo/toolchain environment:
python3 verification/check_ordinary_chain.py /path/to/new-proof-output
```

This creates an isolated generated guest, proof sources, and evidence
manifest. It never adds Verus to the compiler or generated guest manifest.
The proof records two intentional failures separately from the positive
run. For the first measured revision, see
`verification/chain_initial_evidence.json`: 18 verified / 0 errors;
each deliberately wrong variant 17 verified / 1 error; the ordinary stable
Cargo consumer ran 30 result/fuel cases successfully. The source compiler
used for that run was built at a different commit with identical compiler
sources and dependency lock; the manifest records both revisions. No
runtime proof checks or verifier dependency were present in the generated
crate. A general automatically exported proof-aware library interface and
cross-crate consumer proof remain open; the proof-model wrapper is an
initial reusable contract, not a verified production API.

## Generated binary i32 proof family

`verification/verify_i32.py` generates two-argument Wasm fixtures for
`add`, `mul`, `and`, and `rotl`; connects the raw typed instruction
semantics to the exact emitted leaf and dispatcher; generates the
four-slot precondition, state/result postconditions and the original
three-plus-one fuel obligations; and rejects a wrong result and wrong
fuel transformation for each operator. For the wider-word AND projection
and the mask-versus-modulo rotation lowering, it automatically inserts
only erased bit-vector proof statements and verifies that erasing the
insertions recovers the exact emitted body. It does not replace the
executable arithmetic with a model. Native Runtime refinement remains
open, as for the initial chain.

```sh
python3 verification/verify_i32.py --igata-bin /path/to/igata \
  --verus /path/to/verus --output /path/to/new-i32-proof-output
# In the normal stable Cargo environment:
python3 verification/check_ordinary_i32.py /path/to/new-i32-proof-output
```

The measured results in `verification/i32_initial_evidence.json` record
four successful positive solver runs and eight intended negative
rejections. Ordinary generated guests ran 252 result/fuel cases per
operator (1,008 total) with no verifier dependency. The operator set is
explicitly limited; this is not yet an arbitrary integer program proof.

## Generated structured branch proof and native metering tail

`verification/verify_control.py` verifies the emitted `br_if` triangle
whose true path returns 41 and false path returns 7. It automatically
adds ghost snapshots and a dispatcher loop invariant to the actual
`f0` body, checking that erasure restores the original body exactly.
The source control semantics are independent; the emitted configuration
`WIDE = false` is selected from the actual generated crate. The proved
entry is PC zero and a valid three-slot frame.

The Runtime projection now extracts the actual deterministic
checked-subtract/return tail of the generated `Runtime::tick` rather than
reimplementing it. Proof evidence records the actual runtime file, whole
tick body and proved tail hashes. The native cancellation and wall-clock
guard prefix/refinement remains open. The proof captures the path-dependent
fuel charges (five on the taken path, eight on the fallthrough) and
partial scratch state at fuel exhaustion. Wrong branch value and wrong
fuel variants fail the generated invariant/postcondition. This does
not yet establish arbitrary CFG or countdown loop code generation.

```sh
python3 verification/verify_control.py --igata-bin /path/to/igata \
  --verus /path/to/verus --output /path/to/new-control-proof-output
# In the ordinary toolchain:
python3 verification/check_ordinary_control.py /path/to/new-control-proof-output
```

The measured run in `verification/control_initial_evidence.json` used
the independently proved source semantics snapshot, verified 45
obligations with zero errors and rejected each of the two intentional
mutations (44 verified / one failed function). The ordinary generated
guest passed 55 result/fuel boundary cases. Source, runtime and manifest
identities remain unchanged.

## Generated fuel-batched countdown

`verification/verify_countdown.py` generates the exact two-local
countdown fixture, connects the independent inductive source theorem to
the actual batched dispatcher, inserts outer CFG invariants and a
decreasing rank, and annotates the actual inner inclusive range with
erased iterator-index/sequence invariants. The model proves the
conservation of remaining plus completed iterations, bounded batch
prepayment, and the successful result and exact successful metering
`12 * n + 9` across the full decoded i32 input domain. Both the
counter and batch-charge intentional mutations violate the inferred
invariants. It shares the exact native deterministic tick tail with
the branch proof and checks that removing inserted proof annotations
recovers the executable body byte-for-byte.

When there is insufficient fuel, this cut proves the returned
FuelExhausted trap, nonincrease and a remaining-fuel bound below nine.
**The exact remaining fuel and partial scratch state on failure, as well
as native cancellation/time polling refinement, are still unproved.**
Do not conflate the independent source evaluation step count with
Igata's guest fuel.

```sh
python3 verification/verify_countdown.py --igata-bin /path/to/igata \
  --verus /path/to/verus --output /path/to/new-countdown-proof-output
# In the ordinary toolchain:
python3 verification/check_ordinary_control.py /path/to/new-countdown-proof-output --case countdown
```

The pinned measured run in `verification/countdown_initial_evidence.json`
verified 46 obligations and rejected the two intended negative
functions (45 verified / one error each). The real ordinary generated
guest passed 273 cases spanning batch boundaries, high raw bits,
and fuel exhaustion; those tests check the exact residual fuel in
those cases but do not establish it for all inputs. The compiler source,
proof source, actual emitted part, metering tail and manifest hashes
are recorded separately.

## Verus capability inventory

See the [pinned capability disposition ledger](verification-evidence/verus-capability-inventory.md), [exact row and evidence inventory](verification-evidence/verus-capability-inventory.json), and [offline integrity receipt](verification-evidence/verus-capability-inventory-check.json). The offline checker is `python3 -B verification/check_verus_capability_inventory.py --repo .`; its independent negative controls are `python3 -B verification/test_verus_capability_inventory.py --repo .`. These checks validate the inventory and existing identities, not new proofs.

Primary reference: [Verus guide, full chapter inventory](https://raw.githubusercontent.com/verus-lang/verus/main/source/docs/guide/src/SUMMARY.md),
[language support matrix](https://verus-lang.github.io/verus/guide/features.html),
[Cargo verification](https://verus-lang.github.io/verus/guide/cargo_verus.html),
[trusted components](https://verus-lang.github.io/verus/guide/tcb.html),
[ghost erasure](https://verus-lang.github.io/verus/guide/erasure.html).
Evaluate individual capabilities against real proof targets in the following
groups. "Planned" means relevant but not yet discharged; "partial" does not
mean all uses of a feature are verified.

| Capability group | Igata application | Status / limitation |
| --- | --- | --- |
| Specification, proof, executable modes; ghost and tracked data; mathematical integers, booleans, datatypes and equality | Independent Wasm instruction semantics and observations; proof-only overlay without executable overhead | Used for the initial cut; extend tracked ownership to runtime state |
| Function pre/postconditions, returns, recommendations, no-unwind, trait and closure contracts, signature inheritance | Typed function exports, imports, trap ordering, downstream API contracts | Initial entry/leaf/dispatcher conditions used; no-unwind and full dynamic-call/trait contracts planned |
| Machine-word arithmetic/casts, bit operators, mathematical arithmetic; default SMT, bit-vector, nonlinear, ring, computation provers | Wrapping, comparison, shift masks, conversions, trap-on-divide, later SIMD lane semantics | Initial math and bit-vector lemmas used; other operations and provers applied where valid; floating-point support partial |
| Sequence/set/map models, view/deep view, extensional equality, quantified invariants, triggers, witnesses, broadcast lemmas | Typed operand stack, memory bytes, globals, tables, structural equivalence, GC graphs | Initial sequences/store views used; map/set/quantifier scaling and GC planned |
| Recursive specs, induction, lexicographic decreases, loops with break/continue, for/iterator invariants, termination and loop postconditions | Per-instruction and CFG refinement, loop induction, function calls, fuel-preserving batching | Initial bounded source evaluator/induction; general CFG extraction, termination and loop proof generation open |
| Modular proofs, assertions-by, calculation, spec closures, opaque/reveal/hide, separate solvers, proof-performance and quantifier profiling | Composable lowering/optimizer lemmas; scalable per-module obligations; diagnostic and proof budgets | Use when obligations warrant; solver timeouts remain unresolved |
| References/borrows, mutable data, generic functions/traits, executable and specification collection APIs, type invariants, Clone | Runtime slices, frames, snapshots, copy-on-write, logical resource ownership | Verified slice wrapper uses official vstd contracts; GC/snapshots/type invariants planned |
| Logical atomicity, invariant permissions, tracked tokens, verified locks, vstd atomics, thread spawn/join and state machines | Shared memory/atomics, cancellation, component resources and scheduling, lock-free transitions | Planned/refinement required; standard Mutex/RwLock are not directly supported |
| Spec-to-exec and exec-to-spec extensions, proof attributes, generated annotations | Reusable contracts/lemmas for actual emitted bodies; automatic annotation based on typed IR and CFG | Initial narrow proof overlay; generalized proof emission and exported proof metadata planned |
| External specifications, abstract/opaque interfaces, trusted standard-library specs, unsupported Rust/library boundaries | Explicit host contracts, imported routines, runtime observations | Maintain auditable TCB; do not invent assumptions or count an assumed contract as proved |
| Cargo verification, artifact metadata, ghost erasure, recording/resource diagnostics, documentation | CI proof-only jobs, proof reuse in downstream crates, exact evidence, normal Cargo isolation | Initial separate command and no normal dependency; cross-crate reuse and expanded CI still open |
| Unsafe/pointers, cells/interior mutability and unions | Only for an actual relevant implementation boundary | Do not introduce unsafe code merely to use a verifier feature. Keep existing safe-Rust goal. |

The support matrix does not currently cover every ordinary Rust expression
or library. Among important limits, Rust async/await, function-pointer types,
hardware intrinsics, general I/O, user-defined Drop, and standard Mutex/RwLock
have gaps; floating point, dynamic traits, const generics, and some casts
or iterator constructs are partial. Model/refinement proofs for such
boundaries are useful but must not be reported as native implementation
proofs. Keep a named TCB and unproved-boundary list. The pinned Verus
standard library includes a contract for slice `copy_within` in
[std_specs/slice.rs](https://raw.githubusercontent.com/verus-lang/verus/fb52791/source/vstd/std_specs/slice.rs).
This is a standard-library specification in the TCB, not a claim that Igata
verified Rust's standard library or the solver.

### Complementary formal tools

| Tool | Application | Current state / coverage |
| --- | --- | --- |
| [Verus-TLA](https://github.com/anvil-verifier/verus-tla) / `verus_temporal_logic` | Temporal safety, fairness-conditional progress for cancellation, async component resources, competing agents, and wait/notify protocols. Tie transitions back to the implementation | Pinned official source verified (145/0) with existing verifier; Igata temporal transition model/refinement is a separate obligation. Liveness conditional on explicit fairness/host progress |
| [Kani](https://model-checking.github.io/kani/) | Model checking of the *actual* ordinary generated Rust and runtime helpers: arithmetic, bounds, traps, metering, state updates | Initial exact-body chain positive/negative Hosted model checks passed at e50aa9eb; bounded results are not unrestricted theorems |
| [Loom](https://github.com/tokio-rs/loom) | Explore small concurrent executions of real synchronization wrappers under test-only mapped primitives; ownership, ordering, cancellation, wait/wake regressions | Initial notify model run: two positive models and one deliberately wrong count rejected. Loom does not explore every C11 execution; model search success is not a complete memory-model proof |
| Other relevant proof or model-checking frameworks | Independent differential/formal cross-check for remaining unsupported features, e.g. temporal models and arithmetic | Evaluate against a named uncovered obligation before adding separate toolchains. Dynamic tests, fuzzing, and Miri provide further evidence but are not formal proofs |

### Initial Loom schedule check

`verification/loom` is an isolated Cargo workspace with Loom 0.7.3 and a
checked-in lockfile. Its build script copies the actual
`Shared::notify` method from `src/threads.rs` into a proof-only model
with Loom synchronization types. The positive model schedules a
pre-registered waiter and notifier sharing the same mutex and checks
that notification is not lost between checking the flag and waiting.
A second model checks the precise requested count/address. The
deliberate wrong-count body asserts the same condition and is rejected
with the expected diagnostic. The pinned run is recorded in
`verification/loom/evidence.json`.

```sh
cargo test --manifest-path verification/loom/Cargo.toml --locked --offline -- --test-threads=1
```

The model explicitly permits three threads (main, notifier, waiter)
and 1,000 branches per permutation, with no permutation count,
preemption, duration or checkpoint truncation. Its finite modeled
schedule set is not a complete C11 proof. Real host memory, cancellation,
wait timeouts and registration-versus-notify races are outside this
particular model; they remain separate obligations. The root Cargo and
generated crate manifests do not include Loom.

### Actual emitted global state check

`verification/verify_global.py` checks the real emitted dispatcher for
`local.get 0; global.set 0; global.get 0; end`. It automatically inserts
a loop invariant, ghost snapshots, and an extensional sequence assertion;
erasing those additions reconstructs the exact generated body. The
independent source model treats global zero as a valid mutable i32, decoded
from the raw slot, and projects other raw globals as i64. The proof relates
the updated projected store and result to `wasm_global_roundtrip`, preserving
other globals, high slots and memory. Fuel below three leaves state intact;
fuel exactly three commits the global update but traps at the return tick;
fuel at least four returns with the exact fuel subtraction. The native
checked-subtraction fuel tail is copied verbatim; actual native polling,
module linking/resolved global identity, and export-execute refinement are
not yet proved. The typed export wrapper bytes are recorded and its ordinary
Cargo consumer checks 36 value/state/trap/fuel cases, including the partial
global commit before the final metering trap.

The initial pinned independent semantics run (101 source obligations)
plus emitted overlay produced 106 verified obligations, zero errors under
`--no-cheating`; deliberately wrong global write and fuel each yielded exactly
one expected loop-invariant failure. See
`verification/global_initial_evidence.json`. Normal Cargo output and manifest
hashes stayed fixed; proof files and runtime executable files are separate.

```sh
python3 verification/verify_global.py --igata-bin target/debug/igata --verus /path/to/verus --output /tmp/igata-global-proof
python3 verification/check_ordinary_control.py /tmp/igata-global-proof --case global
```

### Independently verified downstream proof reuse

`verification/verify_downstream_chain.py` regenerates and verifies the
actual chain dispatcher and its leaf, checks the intentional wrong-value
and wrong-metering controls, then exports the verified overlay as a
proof-only `igata_chain_proof.vir` and `libigata_chain_proof.rlib` using
the pinned Verus `--export` / `--compile` mechanism. The exact ordinary
part, runtime, library, manifest, Wasm input, compiler, independent
semantics and exported proof-artifact digests are recorded in a separate
consumer identity manifest. A new consumer directory receives only the
two exported artifacts, not producer Rust sources; its Verus invocation
imports the verified contracts instead of reintroducing assumptions or
copies of the implementation.

The downstream consumer proves two successive calls using the imported
public `verify_chain` contract: on a valid three-slot frame with at least
20 fuel, it preserves the typed value, store and high scratch state and
subtracts exactly 20 fuel. A false fuel postcondition and an invalid
two-slot frame fail the consumer's precise postcondition and imported
precondition, respectively. Two independent artifact-selection controls
alter a copy of the proof metadata and the ordinary emitted Rust part;
both are rejected by digest checks before the verifier can import them.

The local run reverified 105 producer obligations, zero errors (including
the earlier exact leaf/dispatcher body and source semantics), exported
that same number of obligations, and checked the imported consumer
(1 verified, zero errors). Each consumer negative returned exit 1 with
one intended diagnostic. Ordinary Cargo on the exact same emitted
artifact passed 30 runtime value/fuel cases. Its independently resolved
Cargo dependency graph was `chain-ordinary-consumer -> igata-guest`
and the guest had no dependencies. Both ordinary source hashes and
proof-only artifacts remained unchanged. See
`verification/downstream_chain_initial_evidence.json`.

This establishes cross-crate **proof-sidecar reuse** for the explicit
non-interrupted Runtime model, not proof of the native generated
`Instance::export_chain` API. The exported rlib is the model/verified
overlay, not a replacement ordinary guest library. Native host
polling, full runtime and export-execute ABI refinement remain unproved.
Ordinary consumers continue to build just the real emitted guest and
never import the sidecar. See the official
[Verus multi-crate workflow and metadata](https://verus-lang.github.io/verus/guide/cargo_verus.html)
for the underlying verification mechanism.

```sh
python3 verification/verify_downstream_chain.py --igata-bin target/debug/igata --verus /path/to/verus --output /tmp/igata-downstream
python3 verification/check_ordinary_downstream_chain.py /tmp/igata-downstream
```

### Verus-TLA proof-only library preparation

The exact upstream [Verus-TLA commit
`ff97d67bd2dd1e3f277dbf182d4c907aa7b0eee8`](https://github.com/anvil-verifier/verus-tla/tree/ff97d67bd2dd1e3f277dbf182d4c907aa7b0eee8)
was fetched by pinned source blob identities and independently run through
our existing Verus 0.2026.12.27.fb52791 toolchain with `--no-cheating`:
145 verified, zero errors. Upstream package 0.1.2 tracks Verus main;
the registry versions checked (0.1.0/0.1.1) instead pin a different
vstd. Directly verifying the fixed source using the already installed
bundled vstd avoids a second toolchain or altering ordinary Cargo
dependencies. The source identities, tool versions, result count, and
log hash are in `verification/tla/upstream_initial_evidence.json`.

```sh
python3 verification/tla/prepare.py --verus /path/to/verus --output /tmp/igata-verus-tla
```

This verifies the temporal logic library itself, not Igata. Its
`init_invariant` rule can connect an initial-state invariant and
transition preservation to the temporal always property;
fairness-conditional progress requires explicitly stated scheduling/
environment predicates. Worker requests, fuel/cancellation polling,
and wait/notify protocols are separate Igata model and native refinement
obligations. No assumption of unconditional host progress is permitted.

### Native address and mutable window helpers

`verification/verify_memory_helpers.py` starts with the actual emitted
memory roundtrip fixture. It extracts the full native `effective_address`
and `Runtime::checked_window` bodies, adds a return contract and closure
contracts, and checks that erasing the closure annotations recovers the
original Rust body text. The address contract proves checked u64 addition
and conversion to usize, rejecting overflow/out-of-range addresses.
The window contract covers arbitrary valid Rust slices (length at most
usize::MAX), success with the exact initial range, failure without any
change, and the prophetic relationship between the final returned mutable
borrow and the original slice: bytes outside the range are preserved.
The proof uses the pinned official vstd slice/option/borrow specifications,
not a handwritten assumption about these helpers.

The pinned Verus run verified both exact helpers (2 verified, 0 errors).
Deliberately changing addition to subtraction failed the address
postcondition, and deliberately returning the wrong length failed the
closure postcondition. Each negative rejected exactly one obligation.
The generated source and normal Cargo manifest stayed unchanged.
See `verification/memory_helpers_initial_evidence.json`.

The generic native `load_from` and `store_to` bodies are **not yet proved** by Verus. The original emitted memory dispatcher using them was not proved at this first helper cut. A separate feature-support
probe of these exact bodies failed with seven unsupported-library
diagnostics (including `first_chunk`, `first_chunk_mut` and integer
byte conversions) under the pinned Verus release. No new unchecked
specifications were supplied. The next step is to establish proofs
for real supported safe-Rust implementation primitives and connect the
actual generated dispatcher, with independent semantic and performance
regression checks. A Kani bounded verification of the existing native
bodies is a complementary obligation.

```sh
python3 verification/verify_memory_helpers.py --igata-bin target/debug/igata --verus /path/to/verus --output /tmp/igata-memory-verus
# To reproduce the separate feature-support probe, add --probe-unproved-native.
```

### Actual fused i32 memory artifact and verified native word operations

The actual runtime now supplies proof-compatible safe-Rust u32 word
primitives, used only by the emitted fused-window i32 load/store path.
The generic native `load_from` and `store_to` match arms remain unchanged.
The specialized implementation performs checked address plus range
calculation, little-endian byte shifts, and an exact checked slice copy.
There is no alternate executable proof shadow and no unchecked new
library specification. The proof runner extracts the exact emitted
dispatcher and all six real native helper bodies (effective address,
checked mutable window, load/store at position, and address wrappers),
automatically attaching contracts, loop invariants and ghost proofs.
Annotation erasure recovers the original helper/dispatcher bodies.

For a canonical typed i32 address, arbitrary raw value slot, arbitrary
valid memory no larger than 2^32 bytes/usize capacity, and no external
interruption, the proof establishes the independent source
`wasm_memory_roundtrip` result/store relation. Fuel below five leaves
memory unchanged; a successful first tick followed by an out-of-bounds
window traps without storing and charges five; fuel exactly five
commits the store and then traps at the return tick; fuel at least six
returns the correct low-32-bit value and exact remaining fuel.
All bytes outside the selected window, globals and high scratch slots
are preserved. The native polling prefix, actual export-execute/link
refinement, other generic helper widths and whole compiler remain
separate unproved obligations.

The pinned proof run recorded 117 verified, zero errors. Deliberately
wrong store value fails the exact byte-state assertion; wrong initial
fuel charge fails the dispatcher outcome/invariant only (one failed
proof function with the expected two diagnostics). Ordinary typed
consumer 384 cases passed against the same emitted artifact, plus
41 ordinary tests (runtime, optimizer, private spans, relocations,
V8 differential) and locked Clippy. See
`verification/memory_initial_evidence.json`.

Performance is a separate acceptance condition. A broader candidate
that also replaced generic load/store match arms was rejected after
the existing release `plainstore` path slowed by 21.7% in paired
measurements; its evidence remains in
`verification/memory_perf_rejected_candidate.json`. Restoring the
generic arms and keeping only the actual fused i32 path gave candidate/
baseline median ratios between 0.9852 and 0.9998 across all six original
private-spans workloads in four alternating process rounds (each
original driver reports eleven samples per workload). The old/new
generated WAT, test driver and manifest were identical. Under the
same Rust 1.101.0 optimization/codegen flags, the actual generated
assembly of all six measured dispatchers and the standalone i32
memory roundtrip dispatcher was byte-for-byte identical. This is
measured regression evidence for these named paths, not a general
performance guarantee. See `verification/memory_perf_final_evidence.json`.
The Kani bounded memory model independently supports old generic
and specialized actual emitted bodies; verify its Hosted result
separately rather than treating ordinary wiring as a model-checker pass.

```sh
python3 verification/verify_memory.py --igata-bin target/debug/igata --verus /path/to/verus --output /tmp/igata-memory-proof
python3 verification/check_ordinary_memory.py /tmp/igata-memory-proof
python3 verification/compare_private_span_perf.py --before /path/to/old/igata --after target/debug/igata --output /tmp/igata-memory-perf --rounds 4
python3 verification/compare_generated_asm.py --before-guest /tmp/igata-memory-perf/before/out --after-guest /tmp/igata-memory-perf/after/out --output /tmp/igata-memory-asm --exports plain fast plainmixed fastmixed plainstore faststore
```

### Initial Kani bounded proof (verified for the named model)

`verification/kani/prepare.py` extracts the actual chain leaf and dispatcher
from the emitted ordinary Rust and the deterministic fuel-update tail of
`Runtime::tick`, preserving their exact text and recording SHA-256 identities.
The candidate has symbolic u64 locals, scratch values, fuel, a symbolic
program counter/base, two high slots, four memory bytes and two global
slots. The two scheduled harnesses check result identity, entry/exit fuel
and trap ordering, and unrelated-state preservation. Four reachability
covers distinguish invalid PC, fuel below nine, fuel exactly nine and
successful return. An unwind bound of 32 is explicit (larger than the largest 24-byte modeled array); do not disable
unwinding/safety checks. Wrong-value and wrong-fuel candidates must fail
only the intended named assertion. A verifier timeout, missing assertion,
unsatisfied cover, undetermined property, or setup failure is not success.
The model excludes the actual polling prefix (host cancellation/deadline),
full runtime state, arbitrary frame shape and downstream host behavior.

Kani 0.69.0 is pinned in the dedicated
`.github/workflows/formal-kani.yml` workflow. The installer is version-pinned
and locked, and the official Linux x86-64 release bundle is checked against
SHA-256 `1e1085ea784c153027bc0160b37fc530efbebad31751158f2a8063684de23e35`
before local-bundle setup. See the
[release](https://github.com/model-checking/kani/releases/tag/kani-0.69.0),
[installation guide](https://model-checking.github.io/kani/install-guide.html),
[verification results](https://model-checking.github.io/kani/verification-results.html)
and [soundness notes](https://model-checking.github.io/kani/soundness.html).
The pinned verifier requires a separate Rust toolchain; the
local development machine does not have sufficient safe space for it while
preserving generated workload caches. The first scoped Hosted run (52978955924, job 164033100656)
successfully installed the pinned solver and emitted the candidate, but
its first positive model check failed an unwinding assertion in
CBMC's library memcmp, leaving 101 properties undetermined.
The gate correctly rejected it. The next candidate expands array equality
to equivalent scalar-by-scalar comparisons and increases the explicit
bound while retaining all safety/unwinding assertions. The revised Hosted run [52979634611](https://github.com/mkusaka/igata/actions/runs/52979634611)
(job 164035347502, compiler revision `e50aa9eb`) passed both chain
positive harnesses: 99 and 223 properties, with all four dispatcher
reachability covers satisfied. Both deliberate mutations failed
only the intended assertion with exit 1. The actual verifier was Kani
0.69.0 / CBMC 6.11.0, and the gate rejected no missing or undetermined
properties. The exact generated-source and checker-log hashes are in
`verification/kani_chain_hosted_evidence.json`; the run artifact ID is
18335698200. This is bounded evidence for the explicit model, not the
native polling prefix or whole compiler. It does not cancel independent
workflow groups or manual runs. Its generation JSON and actual logs are
retained as run artifacts. Root Cargo and generated runtime manifests have no
Kani dependency or proof overhead.

The local preparation evidence in
`verification/kani/initial_preparation.json` records one ordinary Rust model
wiring test passing and two deliberate ordinary mutations rejected; these
are only finite smoke tests, **not Kani proof results**. Three synthetic
result-gate unit tests also passed. Once Kani is installed:

```sh
cargo build --locked --bin igata
python3 verification/kani/prepare.py --igata-bin target/debug/igata --compiler-source-revision HEAD --output /tmp/igata-kani
python3 verification/kani/test_results.py
python3 verification/kani/run.py --output /tmp/igata-kani
```

A successful bounded result still applies to this fixed chain and the explicit
model, not the full compiler or general runtime. Kani's modeled library
and CBMC checks are separate from the Verus proof trust base. This overlap
is intentional independent coverage.

### Actual i64 nontrapping arithmetic and shifts

`verification/verify_i64.py` generates independent two-operand Wasm
programs for 11 i64 operators (add, sub, mul, and, or, xor, rotl, rotr,
shl, shr_u, shr_s), compiles each through the ordinary Igata CLI and
extracts the *actual* emitted leaf or structured dispatcher and the
deterministic tail of the native tick implementation. The positive
proofs use `--no-cheating` and import a previously verified export of
the independent source semantics, not an expected-output oracle generated
from the compiler. The artifacts, input WAT, native source fragment,
compiler and proof/ordinary output identities are recorded in
`verification/i64_initial_evidence.json`.

The initial verified source export (revision `6cc173f`) discharged 144
obligations with no errors. All 11 positive actual-artifact proofs
discharged 5--8 obligations per operator (62 total) with no errors; both
intentional wrong-value and wrong-fuel variants per operator were rejected
at precisely their expected obligation, for 22 negative controls.
In particular signed shift uses a proven bounded masked shift amount,
rather than an assumed relationship between signed and unsigned shifts.
Proofs check result, unchanged modeled memory/globals/high slots, and
fuel debit (entry 3, exit 1). When fuel is exactly 3, the leaf shape
has already copied its result to slot zero whereas the structured shift
shape has only set the scratch slot before the terminal tick traps.
The contracts explicitly distinguish these observable frame effects.
The ordinary consumer run verifies 384 result/fuel/state cases per exact
artifact (8 × 8 boundary operand pairs and 6 fuel values, 4,224 total);
no verifier dependency is in the ordinary guest Cargo graph.

This result covers these named fixed input programs and actual extracted
bodies, not all possible i64 lowering or every compiler optimization.
Real runtime cancellation/deadline polling, actual host dispatch/link,
native div/rem traps and the general frame/control-flow refinement remain
separate unproved obligations.

```sh
cargo build --locked --bin igata
python3 verification/verify_i64.py --igata-bin target/debug/igata \
    --verus /path/to/verus --output /tmp/igata-i64-proof
python3 verification/check_ordinary_i64.py /tmp/igata-i64-proof
```

### Actual unsigned division and remainder trap boundaries

`verification/verify_division.py` emits four exact two-operand i32/i64
unsigned div/rem fixtures. It proves the actual structured dispatcher
and selected integer arms of the native `binary` function, under the
fixed opcode emitted in each dispatcher. Extraction validates that
omitted setup statements are only the known total primitive casts,
and every other match selector is disjoint from the fixed opcode.
The guard, selected arithmetic, fallback and needed casts are actual
source text, not replacement arithmetic. The entire helper and selected
projection have separate hashes. An overlapping-arm mutation for each
opcode must be rejected before verification. The native fuel-update
tail is copied exactly; native polling and the other arms are not proved.

The actual independent source export (revision `6cc173f`) discharged
144 obligations. Each of the four actual-artifact proofs discharged
six obligations (24 total, no errors), including the bridge to the Wasm
source semantics. All three deliberate mutations per operator
(wrong value, wrong zero-divisor trap, wrong terminal fuel tick)
produced exactly one expected failed proof function, 12 in total.
The contracts distinguish insufficient entry fuel (no debit or scratch
change), arithmetic trap after debiting 3 fuel and copying operands
without returning a value, and successful arithmetic followed by a
terminal-tick fuel trap at fuel 3 (partial scratch retained). Success
consumes 4 fuel and copies the result. Memory, globals and high slots
are unchanged under the modeled deterministic tick projection.
All checks use `--no-cheating`.

The ordinary exact-artifact consumer checked 864 boundary cases per
operator (12 × 12 operand pairs and 6 fuel values, 3,456 total),
including 144 actual zero-divisor traps per i32 operator and 36 per
i64 operator. Raw ordinary output and source/guest/proof digests are
recorded in `verification/division_initial_evidence.json`; generated
Cargo has no verifier dependency.

The initial signed division/remainder preflight failures are preserved
in the historical evidence above. Signed division was subsequently
verified as described below. Pinned Verus rejected the actual signed
`wrapping_rem` primitive as unsupported; signed remainder is still
unproved in Verus, and no assumed contract was introduced. Full native binary helper,
other/trapping opcodes, polling, host/link, arbitrary generated programs,
and whole-compiler correctness remain separate obligations.

```sh
cargo build --locked --bin igata
python3 verification/verify_division.py --igata-bin target/debug/igata \
    --verus /path/to/verus --output /tmp/igata-division-proof
python3 verification/check_ordinary_division.py /tmp/igata-division-proof
```

### Actual signed division and overflow

The signed extension to `verification/verify_division.py` proves the
actual i32/i64 signed division fixed-opcode projections and emitted
dispatchers. It connects the pinned
[vstd checked_div specification](https://raw.githubusercontent.com/verus-lang/verus/fb52791/source/vstd/std_specs/num.rs)
to the independent Wasm specification of truncating signed division.
The initial postcondition failure was a missing mathematical bridge
rather than a native execution result. The verified ghost-only bridge
uses widened i64/i128 bit-vector equality to prove signed decode and
encode without relying on the default prover's unspecified truncation;
linear/modular arithmetic and explicit nonlinear lemmas establish
quotient sign, negative divisor relation and in-range casts except the
overflow case. The actual executable Rust projection is identical after
ghost erasure; other opcode selectors are checked disjoint.

A fresh independent source export discharged 144 obligations and both
actual signed division artifacts discharged 16 each with no errors.
Each of four deliberate mutations per operator was rejected at exactly
its intended failed proof function: wrong value, zero-divisor trap,
wrong terminal fuel, and incorrect MIN/-1 overflow classification
(8 total). The unsigned-artifact contracts above already distinguish
metering, partial scratch and unrelated state; signed division extends
the same actual control contract with distinct integer overflow and
zero-divisor traps, both after the entry tick and before the exit tick.

The ordinary exact-artifact consumer passed 864 cases for each signed
operator (1,728 total), with 153 i32 arithmetic traps including nine
overflow traps and 39 i64 arithmetic traps including three overflow
traps. The exact compiler, WAT, generated/native/proof and ordinary
log identities are recorded in
`verification/division_signed_initial_evidence.json`. No proof-only
dependency enters the generated crate or its consumer. The same
runner defaults to all six unsigned/signed division and remainder
artifacts that are supported by this proof; use `--op i32_div_s
i64_div_s` to select the signed fixture suite.

Signed `wrapping_rem` remains unsupported by the pinned Verus version.
A separately scoped actual bounded Kani check of the two signed
remainder dispatchers succeeded, 292 properties and five reachability
covers per operator, four exact negative models each, in
[Hosted run 52992335212](https://github.com/mkusaka/igata/actions/runs/52992335212).
This is the expressly bounded operand domain, not a full signed-range
deductive proof. See `verification/kani/signed_rem.md` and the exact
`verification/kani_signed_rem_hosted_evidence.json` receipts.
Native polling, general
dispatch/linking and all other opcodes remain distinct proof obligations.

### Actual integer comparisons and width conversions

`verification/verify_compare_convert.py` uses one actual ordinary guest
containing 30 fixtures: all ten i32 and all ten i64 relational/equality
comparisons, eqz for both widths, i32.wrap_i64, both i64.extend_i32
variants and all five narrow sign-extension variants. A proof case is
bound to its actual source export name, matching generated export lookup,
FUNC table row and indexed dispatcher. The actual Rust dispatcher body
is preserved after erasing ghost statements and the inserted contracts
and loop invariants. Contract shape is derived from parameter/result
types and the source operator: binary entry fuel 3 and unary entry
fuel 2, terminal fuel 1, exact scratch effects on the failing terminal
tick, result slots and unchanged modeled memory, globals and high slots.
The independently defined source semantics are exported once and reused
by the actual proof cases. Signed comparison and extension use widened
bit-vector decode/encode proofs and explicit arithmetic rather than
assuming a cast/truncation relationship.

All 30 named actual-artifact positives discharged 225 obligations and
zero errors, after a fresh independent source export of 144 obligations
at revision `6cc173f`. Each of the wrong-value and wrong-terminal-fuel
mutations per function was rejected for its expected obligation
(60 exact negative results). The same ordinary generated guest was
consumed without verifier tooling; the ordinary Cargo tree consists
of only the consumer and `igata-guest`. All 31,680 ordinary result,
fuel and unchanged-state cases passed: 1,536 per comparison and
96 per eqz/conversion. The input, compiler, source specification,
whole emitted artifact, each dispatcher, proof/negative and ordinary
output identities are in `verification/compare_convert_initial_evidence.json`.

This is coverage of the named actual fixture dispatcher functions, not
a proof of every generated comparison/conversion, the optimizer/whole
compiler, or the actual native polling/link/host layers. Automatic arbitrary-input proof attachment is now a separate narrow
typed-scalar entry point described below; unsupported program shapes
must not be silently accepted.

```sh
cargo build --locked --bin igata
python3 verification/verify_compare_convert.py --igata-bin target/debug/igata \
    --verus /path/to/verus --output /tmp/igata-compare-convert
python3 verification/check_ordinary_compare_convert.py /tmp/igata-compare-convert
```

### Automatically attaching proofs to admitted typed Wasm input

`verification/verify_typed_scalar.py` admits a deliberately bounded,
independently decoded WebAssembly binary subset, not a fixed list of
export names. The decoder admits a module with only type, function,
export and code sections; one-to-one named exports for 1–64 functions;
one or two ordered i32/i64 `local.get` parameters, exactly one of
the 30 integer compare/eqz/width-conversion operators above, and End.
It checks canonical ULEB32 encodings, types and original body bytes.
The opcode/section/type tables follow the official
[WebAssembly binary instructions](https://webassembly.github.io/spec/core/binary/instructions.html),
[modules](https://webassembly.github.io/spec/core/binary/modules.html)
and [types](https://webassembly.github.io/spec/core/binary/types.html).
The Python decoder and generated-code extraction are trusted, separately
tested preparation, not themselves machine-verified implementations.
This conservative decoder is not a general Wasm validator: even valid
Wasm with an extra nop, an unrelated custom section, another opcode,
additional locals, or a more general CFG is outside its current domain.

Admitted bytes go through the actual compiler, then through the
complete export/FUNC/dispatcher identity gate. Duplicate Wasm functions
may share a generated body only when independent source body digest,
operator, parameter and result types agree; unexpected aliasing or
additional generated dispatchers are rejected. Contracts, loop
invariants, source-lemma invocations and intentional value/fuel mutants
are derived from that typed input and the real emitted Rust. The
positive executable body remains byte-identical after ghost erasure.
The ordinary crate is unchanged by this process; all annotations live
in separate proof candidates. `--prepare-only` explicitly yields
`prepared_not_verified`, never a proof claim. Unsupported input fails
before generation with `unsupported_input` (exit 2); unfamiliar output
shape is recorded as `generated_output_unverified` (exit 3).

The independently tested decoder covers all 30 admitted opcode
encodings and 19 unsupported or malformed controls. The fresh actual
arbitrary-name demo uses four exports in nonregistry order:
`CmpAlpha`, `WideLow`, `CmpBeta`, `SignedNarrow`. The two comparison
exports independently decode to the same input type and body and
actually share one emitted dispatcher; the module has three distinct
generated dispatchers. Positive Verus verification discharged 36
per-export obligations (26 when the duplicate dispatcher projection
is counted once); all eight wrong-value/wrong-fuel mutants were
rejected for their intended obligations. This is coverage of those
actual generated artifact identities, not proof of 36 separate source
functions. Four malformed generated-binding controls, the
`prepared_not_verified` control, and the valid but unsupported extra
instruction were also rejected/recorded independently. The same
ordinary generated guest passed 3,264 ordinary consumer cases;
its Cargo dependency graph is only the ordinary consumer and
`igata-guest`. The compiler/source/runtime/dispatcher/annotation
digests, preparation and unsupported-input receipts and proof outcomes
are in `verification/typed_scalar_initial_evidence.json`.

This entry point derives annotations automatically for arbitrary
admitted modules; it does not prove arbitrary CFGs, all integer
arithmetic, the complete compiler or the native runtime/host/linking
refinement. In particular, deterministic tick fuel/state contracts
do not discharge the separate native cancellation/deadline obligations.

```sh
python3 verification/verify_typed_scalar.py --input-wasm input.wasm \
    --igata-bin target/debug/igata --verus /path/to/verus \
    --output /tmp/igata-typed-scalar
python3 verification/check_ordinary_typed_scalar.py /tmp/igata-typed-scalar
python3 verification/verify_typed_scalar_demo.py --igata-bin target/debug/igata \
    --verus /path/to/verus --output /tmp/igata-typed-scalar-demo
```

### Reusing automatically attached typed-scalar proofs downstream

`verification/export_typed_scalar_sidecar.py` selects an export from an
already verified arbitrary admitted typed-scalar module, validates all
source/guest/function/annotation identities, reconstructs the exact
verified body overlay, and **re-verifies** it while exporting its
Verus `.vir` and `.rlib`. The independent source-model export is included
as a separate compiled dependency. The sidecar contains only binary
proof metadata/rlibs and a pinned identity manifest, not producer Rust
source, and does not alter the ordinary generated library.

`verification/consume_typed_scalar_sidecar.py` lets a separate consumer
import the verified contract using the manifest SHA-256 obtained from
the trusted producer run. This is integrity and identity selection,
not signature/provenance authentication against an untrusted manifest.
The check binds the original Wasm, complete generated part/lib/runtime
and Cargo manifest, selected export/index/table row/dispatcher, and all
four imported metadata artifacts. The consumer builds its own
arity-directed two-call proof, reusing `verify_operation` from the
exported proof, without any producer Rust source at its import path.
The contract covers repeated results, fuel, untouched high slots,
modeled memory and globals in the deterministic no-interruption
Runtime projection.

The actual `WideLow` arbitrary-name i32.wrap_i64 export from the
four-export module above (not a hard-coded compiler fixture) passed
five re-exported producer proof obligations, one downstream proof,
and three intentionally false downstream value/fuel/frame
postconditions were rejected exactly. Four independent incorrect
identity controls (manifest, proof metadata, ordinary generated body,
and original input tampering) failed before import. The ordinary
two-call consumer of the exact same generated guest passed 32
two-call cases (64 native invocations), maintaining ordinary
Cargo dependencies only on itself and `igata-guest`. See
`verification/typed_scalar_sidecar_evidence.json` for the exact
producer/consumer artifact and receipt hashes.

The reusable proof concerns the verified actual dispatcher body and
model store/fuel contract. It does not prove that native
`Instance::invoke`, all host/linking/cancellation behavior, or every
ordinary Cargo user automatically refines that modeled contract.
The native ordinary test is a finite regression check, not a proof of
that refinement or a runtime proof dependency.

```sh
python3 verification/export_typed_scalar_sidecar.py \
    --artifact /tmp/igata-typed-scalar-demo --export-name WideLow \
    --igata-bin target/debug/igata --verus /path/to/verus \
    --output /tmp/igata-wide-low-sidecar
python3 verification/check_ordinary_typed_scalar_sidecar.py \
    /tmp/igata-typed-scalar-demo /tmp/igata-wide-low-sidecar
# Run independently with just the exported metadata directory,
# named ordinary generated artifact/input, and trusted manifest digest.
python3 verification/consume_typed_scalar_sidecar.py \
    --sidecar /tmp/igata-wide-low-sidecar/sidecar \
    --identity-sha256 <producer-manifest-sha256> \
    --guest /tmp/igata-typed-scalar-demo/guest \
    --input-wasm /tmp/igata-typed-scalar-demo/input.wasm \
    --verus /path/to/verus --output /tmp/independent-consumer
```

### Automatically attaching branch and loop proofs to admitted CFGs

`verification/verify_typed_control.py` is a separate narrow binary CFG
entry point, sharing the independent canonical scalar binary reader
and type/section checks. It accepts any supported one-to-one named
export in two explicit i32-input/i32-output instruction shapes:

- A `block (result i32)` with arbitrary canonical signed-LEB32 taken
  and not-taken constants, ordered `local.get 0`, `br_if 0`, drop and
  End. The independent source specification parameterizes both i32
  constants and proves the exact result and arbitrary store frame.
- An exact structured, finite countdown with one i32 local, a nested
  block/loop, `eqz` and `br_if 1` exit, increment/decrement, `br 0`
  repeat, and returned counter. The decoder checks the original
  instruction bytes and depths rather than inferring a loop from
  convenient emitted Rust.

These are explicit recognized CFG families, not arbitrary control-flow
graphs. The independently tested decoder checks signed integer
encodings and source depth/local/sequence constraints, rejecting 16
malformed or unsupported examples. Extra instructions/shapes are
unsupported, not automatically assigned a generic proof claim. After
the ordinary compiler generates the admitted input, the proof runner
checks the complete export/FUNC/dispatcher mapping and frame size.
Unknown optimized output shapes or inappropriate aliasing fail the
preparation gate. Actual proof candidates are generated from those
decoded constants, CFG shape, dispatch index and exact emitted body;
erasing the inserted ghost snapshots, loop invariants and decreasing
variants recovers the same executable Rust. Branch and countdown
proofs share the independently exported source-model crate, not
source semantics copied from the compiler.

The fresh mixed actual demo used arbitrary exports `Pick` (branch
constants -1 and -2147483648) and `RepeatUntilZero` (countdown).
The independent core/parameterized branch export discharged 164
obligations, the two selected actual dispatchers discharged five and
six respectively, and all four deliberate wrong-result or wrong-fuel
mutants failed their intended obligations. Three malformed generated
binding controls were rejected, a wrong-depth Wasm input was rejected
before compilation/verification, and the exact preparation-only
artifact/candidate hashes matched the later verified outputs.
The same actual native guest passed 328 finite ordinary result,
fuel and memory/global frame tests (55 branch, 273 countdown) via
a Cargo graph comprising only the consumer and `igata-guest`.
The exact input/compiler/source spec/dispatcher/proof/ordinary
identities are in `verification/typed_control_initial_evidence.json`.

The branch proof covers both paths, modeled fuel exhaustion, result
and scratch effects, and memory/globals/high-slot frame. The
countdown proof covers all u32 inputs when the modeled fuel suffices,
successful exact total fuel `9 + 12*n`, and bounded-loop invariants
including the actual batching optimization. The initial insufficient-fuel
countdown proof covered FuelExhausted, nonincreasing remaining fuel
below nine, and unchanged modeled memory/globals/high slots. The
subsequent exact failing-fuel/progress strengthening below closes
the remaining-fuel and completed-iteration obligations; complete
partial internal scratch and native refinement remain separate. Native host polling/cancellation/
deadline/link/Instance refinement and whole-compiler correctness
remain separate.

```sh
python3 verification/verify_typed_control.py --input-wasm input.wasm \
    --igata-bin target/debug/igata --verus /path/to/verus \
    --output /tmp/igata-typed-control
python3 verification/check_ordinary_typed_control.py /tmp/igata-typed-control
python3 verification/verify_typed_control_demo.py --igata-bin target/debug/igata \
    --verus /path/to/verus --output /tmp/igata-typed-control-demo
```

### Exact failing fuel and progression in the actual countdown

`verification/verify_countdown_failure.py` strengthens the same
actual `RepeatUntilZero` dispatcher selected by the verified arbitrary
mixed CFG artifact above. Its source-derived budget model is:

- For entry fuel below four, the initial checkpoint fails with
  unchanged fuel and complete scratch.
- Otherwise completed source iterations before an insufficient-fuel
  failure are
  `min((fuel - 4) / 12, input_as_u32)`. Let
  `rest = fuel - 4 - 12*completed`. If rest is below three, remaining
  fuel is rest. If source iterations remain and rest is at least
  three, remaining fuel is rest minus three. Otherwise all source
  iterations have completed and the remaining failure fuel is zero.
- On failure after the initial checkpoint, the actual counter
  equals completed iterations, the low i32 remaining input equals
  the original input minus completed iterations, and the unrelated
  high scratch slot, modeled memory/globals and high ABI slots are
  unchanged. On success the previous exact result and fuel contract
  is preserved.

The exact quotient/remainder identity is proved with the standard
division lemma and explicit integer quotient uniqueness, not an
arbitrary fuel assumption. Only erased ghost proof checkpoints and
the stronger postcondition are inserted at the real
`tick(3)`, `tick(9)`, and terminal `tick(1)` boundaries. Removing the
new proof-only text recovers the previous byte-identical actual
overlay; the generated Rust crate is unchanged.

The real selected actual-artifact strengthened proof passed seven
obligations, with the two deliberately false remaining-fuel and
completed-progress claims each rejected in exactly one proof function
for the expected postcondition or assertion. The initial failed
quotient proof and final successful proof/negative hashes are recorded
separately in `verification/countdown_failure_initial_evidence.json`.
The previously executed 273 ordinary countdown cases are bound to
the same unchanged input/generated part/runtime/lib/manifest. No
proof-only dependencies or runtime instructions are added.

This cut initially did not determine every intermediate scratch slot
(notably the condition/result temporary); the complete raw scratch
failure-state strengthening below closes that obligation for the same
actual dispatcher. Arbitrary external interruption checkpoints and
actual host polling and `Instance::invoke` refinement remain unproved. It is not a general proof of all loop
lowering and optimized batching for arbitrary source programs beyond
this independently admitted countdown shape.

```sh
python3 verification/verify_countdown_failure.py \
    --artifact /tmp/igata-typed-control-demo --export-name RepeatUntilZero \
    --verus /path/to/verus --output /tmp/igata-countdown-failure
```

### Exact raw scratch at actual countdown failure

`verification/verify_countdown_failure_frame.py` extends the same
actual countdown proof without touching executable Rust. With
`done = available_iterations(n, fuel)` and
`rest = fuel - 4 - 12*done` when the initial checkpoint succeeds,
the strengthened failure-state invariant proves all four raw scratch
slots, not just their type projection or returned result:

- Slot 0 retains the entire original raw input when no iteration
  completed; after one or more iterations it is the canonical
  zero-extended remaining i32 input.
- Slot 1 is the completed iteration count.
- Slot 2 retains its initial raw value at an early failed loop-entry
  tick before any iteration, and otherwise records the condition
  result or final result temporary exactly: zero during incomplete
  iteration work, one at the failed exit transfer checkpoint, or
  the completed count at the final failed return checkpoint.
- Slot 3 is unchanged, as are modeled memory, globals and high ABI
  slots. A failed initial tick preserves all four scratch slots.

These assertions are established at the existing actual dispatcher
loop and batched iteration invariants. The exact failure fuel and
successful full raw frame contract already proved remain intact.
Erasing the new ghost-only text recovers the previous verified
overlay, whose own proof-only erasure recovers the ordinary emitted
body. The fresh actual selected-artifact proof has seven verified
functions and zero errors (strengthened obligations on those same
proof functions, not seven additional generated functions).
The independently false exit temporary and falsely truncated raw input
claims were each rejected in exactly one proof function for their
expected assertion. Exact receipt and artifact identities are in
`verification/countdown_failure_frame_evidence.json`; the earlier
273 ordinary tests are on the same unchanged artifact. Native
external cancellation/deadline/host execution refinement and
general compiler correctness remain separate.

```sh
python3 verification/verify_countdown_failure_frame.py \
    --artifact /tmp/igata-typed-control-demo \
    --failure-proof /tmp/igata-countdown-failure --export-name RepeatUntilZero \
    --verus /path/to/verus --output /tmp/igata-countdown-frame
```

### Dedicated bounded Loom gate

The existing isolated Loom model has a dedicated Hosted workflow with
path-scoped push/PR triggers, independent manual runs, and pinned
ordinary Rust 1.101.0, mold 3.1.0 and locked Loom 0.7.3 dependencies.
The runner verifies the registry lock and re-extracts the exact actual
`Shared::notify` source and intentional incorrect count variant. It
requires two named positive tests and the named negative test with the
specific count-mismatch panic (left 0, right 1), not just a successful
Cargo exit. It retains actual extraction, raw schedule log, source,
lock, tool and result digests. The dedicated job is independent of
ordinary Cargo consumers and other formal workflows; it does not
claim native concurrency or all C11 executions.

The strict parser unit controls and re-execution of the already built
local bounded Loom model passed, with exact source extraction checked
against the existing actual generated model. See
`verification/loom/runner_local_evidence.json`. The new fresh Hosted
gate's result remains pending until that actual run completes.

```sh
# Fetch the locked isolated proof dependencies when needed.
cargo fetch --manifest-path verification/loom/Cargo.toml --locked
python3 verification/loom/run.py --target /tmp/igata-loom-target \
    --output /tmp/igata-loom-evidence
```

### Automatically attaching memory and mutable-global state proofs

`verification/verify_typed_store.py` extends the conservative binary
decoder to two additional **separate** stateful module families. It
accepts one nonshared memory32 declaration with checked page limits
and direct i32 store/load roundtrips at memory index zero, natural
alignment and offset zero, or one mutable i32 global initialized by
a canonical i32.const and exact set/get roundtrips. Source names are
not fixed; the decoder checks the typed parameters, original
instructions and declaration, and accepts no imports, extra resource
or arbitrary instructions. Four decoder test methods cover 20
invalid/unsupported examples. These cut-specific source/metadata
checks are not a general Wasm validator or an initialization theorem.

The proof runner binds every actual export, function table entry,
dispatcher frame, and **typed public wrapper** to the independently
decoded source. Identical source bodies may share a dispatcher only
with independently equal body/type identity; each named wrapper
still has an exact source-derived typed raw slot conversion and
execute-index check. The memory proof uses the six exact existing
native address/window/fused-u32 helper bodies and actual emitted
dispatcher with erased proof annotations. The global proof uses the
actual mutable global-0 dispatcher with modeled high-global and
memory frame. An already validated independent source-export
artifact may be reused (its source spec, compiled metadata and
registry SHA-256 identities are checked); otherwise the runner can
export an independent source model itself. Normal generated code
and Cargo dependencies remain unchanged.

The fresh actual demo has two separately compiled modules. Both
have arbitrary export names `First` and `Second` with independently
decoded identical source bodies and two distinct typed wrappers,
sharing one actual dispatcher per module. The memory declaration
has two initial pages and max three; the mutable global initializer
is the i32 bit pattern of -17. Real Verus verified 16 obligations
for the memory dispatcher/native helpers and five for the global
dispatcher, using the existing independently proved 164-obligation
source export. Four intentionally wrong generated store/global
or fuel expressions failed their intended proof obligations.
Eight altered output identity controls (wrong export/FUNC/typed
wrapper execute binding and extra dispatcher, per module) were
rejected before solver execution; omitted proof execution remains
`prepared_not_verified` with identical candidate hashes, and
unsupported input (changed memory offset or immutable-global
shape) is explicitly rejected before generation.

Ordinary actual typed native API tests of the same generated guests
passed 840 finite value/state/trap/fuel cases: 384 per named memory
wrapper and 36 per named global wrapper (768 and 72). The tests
also observe two initial memory pages and the typed -17 initializer,
preserve raw unchanged global state on early fuel failure, and check
untouched memory/global/high-global state. Each ordinary Cargo graph
contains only its consumer and `igata-guest`. These are finite
native checks, not proofs of native initialization, native link,
`Instance::invoke`/execute, arbitrary interruption, or whole compiler
refinement. The compact identity/actual solver/ordinary receipts,
including the first pre-verifier environment failure, are in
`verification/typed_store_initial_evidence.json`; the large local
artifact copies remain in temporary scratch and Hosted replay
retains its own fresh receipts.

```sh
# Reuse a verified independent source export from the mixed control demo.
python3 verification/verify_typed_store_demo.py \
    --source-proof /tmp/igata-typed-control-demo --igata-bin target/debug/igata \
    --verus /path/to/verus --output /tmp/igata-typed-store-demo
python3 verification/check_ordinary_typed_store.py /tmp/igata-typed-store-demo/memory
python3 verification/check_ordinary_typed_store.py /tmp/igata-typed-store-demo/global
# Arbitrary admitted named stateful binary, no fixed demo name:
python3 verification/verify_typed_store.py --input-wasm input.wasm \
    --igata-bin target/debug/igata --verus /path/to/verus \
    --output /tmp/igata-typed-store
```

### Coverage expansion and acceptance

- Prove original typed integer instruction semantics, including wrapping,
  signed/unsigned traps, casts, rotates and shifts; connect each actual output.
- Prove control-flow extraction, branching, local/global transitions, linear
  memory bytes and bounds, partial effects on traps, and loop invariants with
  original fuel observations.
- Prove runtime transitions and abstraction relations (actual tick/cancel/
  deadline, memory/table/GC, state snapshots, host capability boundaries).
- Generalize proof annotations from source types and CFG, produce no
  unsupported proof claims, test deliberately wrong code for each applicable
  lowering rule, support an actual proof-aware downstream consumer, and track
  proof coverage independently of ordinary tests.
- Report each obligation as verified, unproved, unsupported, or blocked with
  the exact tool/input/output identities, assumptions, and evidence. Gate
  verified claims on real solver success. Manage proof jobs separately from
  runtime builds so normal Cargo has no verifier and no runtime proof overhead.

Do not start multiple memory-intensive verification/build workloads on a
constrained machine. Install a pinned verifier/toolchain separately, record
available capacity, and schedule solver jobs alongside tests rather than
turning resource failures into coverage claims.

## Registered Verus Hosted reruns

The independent source model and current actual-artifact proof runners
also have a dedicated `formal-verus` workflow. It builds the ordinary
compiler with stable Rust, then downloads the official Verus release
0.2026.12.27.fb52791 and checks its archive SHA-256
`5ba9497f2f90cf652b3aced4b5cb259cac6345b69f47c4c704c6a8702e78ac75`.
The isolated proof compiler uses Rust 1.100.1 x86-64; the ordinary Cargo
consumer step uses the standard stable toolchain, not the proof toolchain.
The workflow has a distinct ref-level concurrency group and readonly
repository permissions; its automatic runs do not supersede Kani or
DuckDB, and manual runs are independent.

`verification/verus/run_suite.py` enumerates all accepted source negative
files and registered actual-artifact harnesses. A source negative must
reject exactly its intended `incorrect_*` postcondition in the exact
negative source file; missing, duplicate, unrelated, timed-out or
unregistered cases fail the job. The positive source model and actual
runners use `--no-cheating`. Actual artifacts, their proof generation
and intended negative mutations have separate receipts. Ordinary Cargo
consumers check the digest of each original emitted part and manifest
and run separately without the verifier. Predicate-only proofs do not
create an ordinary guest consumer. If an artifact did not verify, its
normal fixture is recorded as blocked, not as accepted. The dedicated
TLA upstream step also checks the tracked source SHA-256s and all 145
upstream obligations and separately invokes the actual-mapped abstract
worker temporal runner on that pinned library, including its intentional
negative controls. Neither passing library nor abstract protocol is a
native Runtime refinement proof. New verification runners must be explicitly registered instead of
being silently skipped. The suite continues other cases after a failure
and returns failure if any required case is not established. Run artifacts
preserve source/solver receipts, generated proof bodies and ordinary logs.

The new strict result parser passed three synthetic controls and one
actual intended-failing original chain source proof (101 verified, one
expected postcondition rejection at its exact source location using the
previous source model). The actual native memory-helper proof guest's
separate ordinary Cargo consumer also passed 21 finite memory byte,
borrow-window/address and whole-store boundary checks (ordinary Rust
1.101.0; [receipt](../verification/memory_helpers_ordinary_initial_evidence.json)).
This ordinary result does not prove the unsupported native byte
conversion helpers or whole emitted memory dispatcher. The complete
registered Hosted Verus run against the combined current model has not
yet executed; successful local fixtures and prior per-cut proofs do not
imply its result, nor prove the general compiler or runtime.

The first dedicated [actual Hosted Loom run](https://github.com/mkusaka/igata/actions/runs/53000936806) completed successfully at d1f1104 (job 164106667716): three Cargo tests passed, including the intended mutant failure assertion checked by the harness. Its [compact exact receipt](../verification/loom_notify_hosted_evidence.json) binds the extracted notify method, source, lock, model, toolchain and artifact. This repeats the bounded three-thread preregistered-wait model; it does not establish the complete native wait protocol, arbitrary thread counts, scheduler fairness or C11 refinement.

[Actual Hosted integer-memory width matrix](../verification/memory_widths_hosted_evidence.json) completed all eleven bounded Kani lanes at 82e24764 (run 53003706469): each positive had 572 checked properties, all six reachability covers, no failure, and all four source mutants failed the sole intended outcome assertion. Across the matrix, 55 exact candidate hashes matched the preparation, and ordinary native consumers passed 14,784 cases. The proof has a fixed 16-byte modeled memory and no complete native Instance/polling refinement. The [dedicated actual floating-sign Kani matrix](../verification/float_sign_hosted_evidence.json) completed all six lanes at ce0b81a2 (run 53006415877): four unary lanes each 326 properties and six covers, two copysign lanes each 365 properties and seven covers, all 18 independently mutated candidates failed the sole intended assertion, 24/24 candidate identities match local preparation, and current-source ordinary raw/typed native 8,640 calls passed. The proof is a bounded exact native sign-bit projection, not full numerical/native Instance or polling refinement. Verus native floating helper support remains explicitly absent.

[Actual six native bit-count cases](../verification/bitcounts.md) use the independent source integer ops plus pinned vstd intrinsic bridge and the actual emitted body with ghost erasure check: each 31 verified/0 errors, 12 exact intended negatives (each 30/1), and actual ordinary 9,720 raw/typed cases, two ordinary packages only. Common supporting proof functions repeat per dispatcher; these are not 186 unique source theorems. Native polling/full runtime/whole compiler refinement remains unproved. Fresh registered dependent proof/ordinary replay remains pending.

Exact terminal literal or-pattern/guard match remains unsupported by Verus. The [independent bounded native Kani preparation](../verification/kani/optimizer_terminal_literal.md) completed 15,360 finite ordinary cases and five precise mutated-body rejections; an independently scoped 32/64 width actual Kani matrix is registered with 12 covers per variant, exact positive and five intended single-label negative gates and partial receipt preservation. Actual symbolic results are still pending. This neither replaces the independent literal-model theorem nor establishes full optimizer correctness.

## Additional resolved GC store, emit counter, and signed division sidecar cuts

Independent exact projected GC heap fields/alloc and invariants: [180/10](../verification/wasm_gc_heap_evidence.json), [185/5](../verification/wasm_gc_heap_preservation_evidence.json); array fill/copy/overlap and state preservation: [187/8](../verification/wasm_gc_array_bulk_evidence.json), [194/3](../verification/wasm_gc_array_preservation_evidence.json). Every named negative was rejected by its intended postcondition. Resolved exact-layout types only; no native GC/covariance or full graph refinement.

[Exact emit counter and fallback projection](../verification/optimizer_emit_threshold_initial_evidence.json) is actual Verus 3/0, three exact negative source mutants and four intended diagnostic sites, with projected executable flush-result contracts; native drain/string/emitter and caller pending invariant remain open.

[Actual named division artifact](../verification/typed_division_initial_evidence.json): seven exports, six actual dispatchers, two signed 16/0 and four unsigned 6/0, twenty intended negative variants, seven binding controls, independent unsupported decoder/prepare controls, and 12,096 ordinary raw/typed calls. [Selected signed division sidecar](../verification/typed_division_sidecar_evidence.json): producer reproof16/0, independent consumer1/0 with five intended negatives and five identity controls. Prior ordinary evidence is the same exact generated artifact; no added verification dependency. Native Instance API refinement is unproved. Fresh complete Hosted suite replay remains independent.

[Independent exact float integral rounding](../verification/wasm_float_integral_evidence.json): actual 426/0, eight exact intended negative postconditions (434/8 with successful fixture proof hints); f32/f64 ceil/floor/trunc/nearest-even total admissibility including NaN/infinity and sign-preserving exact integral value. Native rounding/runtime and full generated artifact refinement separate.

[Independent exact float sqrt](../verification/wasm_float_sqrt_evidence.json): actual 402/0 and eight exact intended negatives with two successful fixture obligations (404/8). Squared neighboring midpoints, finite floor-square index existence and nearest-even uniqueness plus signed-zero/NaN/infinity special relations, no irrational sqrt axiom. Native/actual emitted and SIMD sqrt remain separate.

[Independent whole-vector float uniqueness](../verification/wasm_simd_float_unique_evidence.json): 418/0 and three exact basic negatives. The full mathematical deterministic or ordinary-nonNaN theorem is positive-verified; prior transparent ordinary negative controls hit solver rlimit and remain unaccepted. The [ordinary exact logical wrapper](../verification/wasm_simd_float_unique_ordinary_evidence.json) freshly reverified normalized source 423/0 and one strict intended 423/1 negative after removing exactly one trailing ASCII space; old receipt was held (not modified). Exact opaque pre/post iff, admitted witness and unchanged generalized theorem establish the ordinary logical control despite earlier unaccepted transparent rlimits. No native implementation proof is claimed. [Integral float SIMD lanes](../verification/wasm_simd_float_integral_evidence.json) 434/0 and five intended negatives, independently modeled exact per-lane ceil/floor/trunc/nearest and special patterns; native/actual emitter and full unary-vector refinement remain open.

[Independent SIMD float square-root lanes](../verification/wasm_simd_float_sqrt_evidence.json): 409/0 and strict 410/4 (four intended negative controls, one successful witness obligation). The [exact ordinary predicate wrapper](../verification/wasm_simd_float_sqrt_ordinary_evidence.json) independently checks 414/0 and one intended 414/1 negative, with exact opaque predicate equivalence, admitted mathematical result, nonvacuous zero-lane witness and reconnected unchanged conditional per-lane uniqueness theorem. The original direct ordinary ambiguity negative hit a solver resource limit and remains unaccepted. These are source-level independent mathematical lane semantics, not a whole unary-vector, native SIMD or actual emitted compiler refinement.

[Independent mathematical SIMD square-root whole-vector identity](../verification/wasm_simd_float_sqrt_whole_evidence.json) 422/0 and four exact intended negatives. For admitted source f32x4/f64x2 lane-wise sqrt outputs, byte/lane extensionality and previous scalar/lane proof compose identity when the profile is deterministic or inputs exclude NaN-producing lanes. Ordinary NaN output plurality, whole machine frame/fuel and actual emitted/native SIMD remain out of scope.

[Independent W03 seed byte-frame model](../verification/w03_seed_frame_evidence.json) actual4/0 and strict4/3 exact false swap, length and guard postconditions. For arbitrary two u64 values and an admitted aligned memory32 16-byte result window, both little-endian words read back in input order and all outside bytes and length remain unchanged. This is source-level mathematical frame evidence, separate from the genuine W03 ordinary integration fixture; it does not link this model to native Canonical ABI/Runtime/host behavior, F02–F04 or a whole-compiler proof.

[Independent W03 string descriptor and byte-frame model](../verification/w03_string_frame_evidence.json) actual9/0 (includes four prior seed-frame obligations, five observed additional obligations) and strict9/3 for byte-versus-character count, word swap and spurious NUL controls. It models arbitrary byte payloads and disjoint in-bounds aligned memory32 descriptor/payload regions, exact frame and empty payload; no UTF-8 validation, allocation, Canonical ABI native implementation, component lowering or emitted proof linkage.

[Independent mathematical whole-vector integral-rounding identity](../verification/wasm_simd_float_integral_whole_evidence.json) 447/0 and four strict intended negatives (base 434 rechecked). The four standard integral round operators on f32x4/f64x2 compose exact byte equality for deterministic profiles or admitted vectors excluding NaN-result lanes. No ordinary-NaN uniqueness or actual emitter, native implementation or general refinement implied.

[Independent W03 child memory identity/frame model](../verification/w03_child_memories_evidence.json) actual13/0 (nine prior obligations rechecked, four additional) and strict13/3 false postconditions. Caller-supplied resolved map and distinct admitted memory identities imply exact noninterference and commutation of the two modeled updates. Names alone do not imply independence; an alias witness is explicitly mathematical. No actual component linker map extraction, native state representation, host/allocator/fuel/trap refinement, or production behavior follows. Genuine W03 ordinary two-child and alias-mutation evidence remains separate.

[Independent W03 single Unicode scalar encoding model](../verification/w03_utf8_scalar_evidence.json) actual18/0 and strict18/4 with intended false byte-width, overlong, surrogate and upper-bound controls. For every u32, validity/encoding width and forward decode are checked; any accepted single-scalar byte sequence reencodes identically under the independent shortest canonical relation. Not arbitrary UTF-8 stream or UTF-16, native allocator/actual Canonical ABI/runtime/compiler proof. The separate frame and genuine ordinary Unicode regressions do not supply that linkage.

[Independent W03 UTF-8 text and descriptor composition](../verification/w03_utf8_text_evidence.json) actual35/0 including 27 prior obligations (eight observed additions), strict35/3 named invalid interior scalar, embedded NUL and empty-text terminator controls. Independent mathematical sequence encoding and exact admitted byte representation compose with abstract memory32 descriptor and frame under capacity assumptions. No actual native validation, allocator, multi-child linking or generated compiler refinement follows.

[Independent SIMD integer/float conversion source formulas](../verification/wasm_simd_float_int_convert_evidence.json) actual457/0 and six strict intended negatives (457/6); eight signed/unsigned standard conversion shapes include saturating i32 truncation, low-lane conversion and explicit upper zero, independent rounding/sign and conditional whole-byte result. Actual native/emitted/relaxed SIMD, state/fuel/frame and compiler-wide refinement remain unproved.

[Exact W03 negative-name registry correction](verification-evidence/formal-w03-negative-registry-correction.json) preserves the prior aggregate preflight failure and existing local mathematical proof receipts; explicit pinned names/digests/counts/spans admit these five source families without loosening earlier `incorrect_` gates. Strict parser controls actually passed 18/0. No fresh aggregate theorem/ordinary result is inferred.

[Independent SIMD float width conversion](../verification/wasm_simd_float_width_evidence.json) actual454/0 (base447 rechecked) and six exact intended negative controls (454/6). Mathematical promote-low and demote-zero include exact finite low round-trip/sign, ignored high lanes and zero upper lanes; conditional whole-vector identity is restricted to deterministic or relevant non-NaN inputs. Initial missing-import compile failure retained, correction import-only and independently verified. Native/actual emitted implementation, relaxed variants and whole compiler/frame/fuel remain open.

[Independent W03 argument-list mathematical layout](../verification/w03_argument_list_evidence.json) actual42/0 and strict44/3 (two additional proved witness helpers); exact old failed negative attempts [retained](../verification/w03_argument_list_negative_preflight.json), not accepted. Admitted arbitrary memory32 list elements compose independent byte-width placement and distinct outer element count/inner byte count, exact readback and outside-frame preservation. Exact source/three negative spans plus two successful witness helpers specifically pinned in registry; no generic additional false obligations or weakening. This is not actual native component/allocator/ABI realization.

[Exact named list-registry extension parser controls](verification-evidence/formal-w03-list-named-gate-extension.json) preserve prior separately pinned registry correction and actual mathematical list evidence, admit only the precise verified source/name/span and two named true witnesses, require minimum44 in the negative run, retain all earlier gates. Actual synthetic 18/0; no new aggregate solver or ordinary success.

[Independent standard SIMD float sign/comparison/minmax whole-vector cut](../verification/wasm_simd_float_misc_whole_evidence.json) actual430/0 and seven strict intended negative controls, plus [exact opaque double-negation bridge](../verification/wasm_simd_float_misc_whole_neg_bridge_evidence.json) actual433/0 and one strict intended negative, exact original equality and witness. The earlier transparent negative solver limit remains unaccepted. Mathematical full-bit absolute/negation, comparison masks and conditional standard min/max with opposite signed zeros; pseudo min/max, relaxed operations, native/emitter and state/frame/fuel refinement remain separate.

[Historical actual emitted discriminant helper](../verification/w03_discriminant_evidence.json) actual3/0 and3/3 strict executable body mutants. Exact retained old generated output, origin hash and ghost erasure independently bound to historical source; the three executable mutations keep identical contract, unlike model false-postcondition negatives. The precondition-free usize function chooses tag width 1/2/4 with explicit count domain. Current compiler/complete variant layout, actual caller selection, runtime usage, native refinement and downstream proof generation remain unproved. Separate recorded-origin checker and pinned executable negative gate; no fresh ordinary build.

[Independent standard SIMD pseudo minimum/maximum](../verification/wasm_simd_float_pseudo_minmax_evidence.json) actual425/0 and five strict intended negative controls. Exact lane selection from independent strict float-order predicates, original left bits for unordered/tied comparison (including NaN payload or opposite signed zeros), whole-vector equality under this mathematical source relation. Separate from standard min/max and not relaxed/native code emission, actual compiler or frame/fuel proof.

[Historical W03 generated verification-only executable profile and source-free sidecar](../verification/w03_discriminant_sidecar_evidence.json): actual generated producer3/0, source-free consumer2/0 and exact wrong client0/1, immutable historical producer shape/origin/byte identity and distinct proof-only exported artifacts, ten intended stale/shape/bundle controls. Reproducible source and compact receipt, no proof binary publication. The aggregate checks this **recorded historical receipt** distinctly, not a new source-free proof/ordinary run or current compiler/general F04 theorem. No unknown body or different producer with self-consistent digest admitted; bundle identity is not a signature.

[Independent mathematical UTF-16 single scalar](../verification/w03_utf16_scalar_evidence.json) 23/0 (18 prior included) and strict23/4 exact false width/surrogate-order/lone/high and adjacent BMP controls; one scalar/unit relation and existing UTF-8 composition, not native encoder or stream.

[Historical sidecar recorded-receipt gate](verification-evidence/formal-w03-historical-sidecar-recorded-gate.json) and the separate UTF-16 source-name/span controls preserve exact source classification and fail closed on changed identity, spans or diagnostics. Local synthetic parser suite actually passed 20/0 after these additions; no fresh solver/ordinary run.

[Independent UTF-16LE stream mathematics](../verification/w03_utf16le_stream_evidence.json) actual34/0 and four strict intended negatives, includes 23 prior obligations, exact scalar-list and stream canonicality under checked half-open reads, not native parsing. [Normalized independent abstract spool ordinal/concat](../verification/spool-math/receipt.json) fresh actual11/0+11/5, exact -1 whitespace and unchanged negative, both raw log bytes identical to prior verified proof and embedded in clean receipt. Prior strict diff-check rejection retained; exact payload/coverage premises, no actual compiler/IO/runtime/performance proof. [Restricted independent relaxed SIMD min/max model](../verification/wasm_simd_float_relaxed_minmax_evidence.json) actual438/0+438/7 strict, distinct fixed configured choices per operator for all relevant lanes, deterministic standard equivalence or ordinary non-NaN, ordinary nonzero choice with NaN excluded. Initial proof failure retained, no native process/config or actual runtime/emit proof.

[Historical actual emitted component work-budget debit helper](../verification/w03_debit_evidence.json) actual7/0 and strict executable body mutants8/3 (one additional true constant obligation); exact old function and Trap/result/limit support bytes and ghost erasure bound, three unchanged-contract wrong behaviors. Conditional local failure preserves budget, success subtracts exact cost. This is **component allocation/work budget**, not Wasm instruction fuel; subsequent caller failure after successful debit can have budget effects. No actual fresh guest/native Instance, all caller charge rules, complete compiler/runtime or broad F04 proof. Separate recorded-source provenance and pinned executable negative registry; normal Cargo unchanged.

[Independent relaxed FMA finite](../verification/wasm_simd_float_relaxed_fma_finite_evidence.json) 425/7, [concrete two-width divergence](../verification/wasm_simd_float_relaxed_fma_divergence_evidence.json) 434/5 and [same-format full mathematical special/finite relation](../verification/wasm_simd_float_relaxed_fma_full_evidence.json) 437/8, each positive0 errors and exact intended negatives. Conditional whole identity and ordinary NaN alternatives remain scoped; no actual global runtime selector/native emission. [Historical span executable helper](../verification/w03_span_evidence.json) 9/0+10/3 exact positive-alignment local arithmetic only; [historical debit source-free sidecar](../verification/w03_debit_sidecar_evidence.json) actual producer8/0, client1/0, false client0/2, 11 controls recorded-only; no current native/allocator or general compiler proof. [Normalized string-lift math](../verification/w03_string_lift_evidence.json) 45/4 and [UTF-16 ASCII mask model](../verification/w03_utf16_ascii_evidence.json) 42/4 exact, not native encoder or actual emitted equality. [Abstract range](../verification/spool-range/receipt.json) 19/6, [ordered reachability](../verification/reachability-math/receipt.json) 9/6, [stable-filter](../verification/stable-filter-math/receipt.json) 6/6, each verified positive and intended negatives, prior failed witness/positive controls preserved. Not actual IO/compiler/Plan extraction/observer/performance.

## Verus capability inventory

The [pinned official Verus capability inventory](verification-evidence/verus-capability-inventory.md) and [machine-readable classified rows](verification-evidence/verus-capability-inventory.json) cover the pinned guide outline (158 linked unique entries,28 unlinked) and its ordinary Rust feature matrix (100 rows: S62/P23/U12/V3). Exact source/receipt identities for14 applicable evidence pairs and explicit supported/partial/unsupported/TCB/not-used boundaries are recorded. This is a source-linked inventory of published capabilities, not a claim that the whole language or every applicable native compiler feature is verified.
