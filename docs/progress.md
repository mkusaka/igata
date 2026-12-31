# Engineering record

## 2026-12-30

This is a record of observed milestones against the [plan](roadmap.md).
Re-run the linked tests for the particular revision and guest you ship.
The project is experimental.

| Stage | Evidence and remaining boundaries |
|---|---|
| 0. Baseline | [Benchmark matrix](performance.md) covers native Rust, C, V8 and Wasmtime. [AOT comparison](aot.md) adds WABT wasm2c. |
| 1. Control | 177 scalar exports with 96 cases each against V8. Explicit continuations handle nested calls, tail calls and multiple results. |
| 2. State | Generated zlib decompression, indirect calls, passive segments and [17,240 Wasmtime comparisons](differential.md) across four seeds. |
| 3. Isolation | Abort-profile trap tests, fuel, cooperative cancellation, worker futures and a process watchdog. Hosts must bound external work. |
| 4. WASI | [Preview 1](wasi.md) with isolated files and snapshot support. SDK 35 builds zlib, Lua and SQLite. The extended suite checks 19 Lua scripts, 20 upstream SQLite checks and 1,000 SQLLogicTest queries. |
| 5. Performance | Constant folding, bounded countdown batches, leaf substitution, hot function profiles, LLVM PGO, body reuse, explicit export selection, packed data, packed lane arithmetic, opt-in SSE2 or NEON and sharded builds. Results vary by kernel. |
| 6. Scale | [QuickJS, MicroPython and SQLite](workloads.md) run source or queries. [Graphviz](large.md) renders three complete SVGs for byte comparison. |
| 7. Recipes | [Build recipes](build.md), lock checking, explicit files for packaging and offline guest tests. Build commands run with the builder's permissions. |
| 8. Bindings | Clang declarations and explicit handle policies. The [SQLite example](../recipes/sqlite-memory) combines generated ownership and a handwritten VFS and SQL API. The [SDK job](https://github.com/mkusaka/igata/actions/runs/52561230490/job/162628874130) passed. |
| 9. Proposals | [Runtime tests](runtime.md) cover SIMD, memory64, legacy and modern EH, GC and stack switching. [Threads](threads.md) adds atomics and SDK pthreads. [Components](components.md) covers core linking, WIT, canonical adapters and Rust WASI Preview 2 commands. |
| 10. Large inputs | [Full programs](large.md) exercise CPython startup and standard library imports, GoogleSQL formatting, parsing, catalog analysis, prepared execution, the query CLI and SQLite comparisons. |
| 11. Maintenance | [Scheduled revision reports](build-monitor.md) and [manual provenance](provenance.md). No release or attestation was published as part of development. |
| 12. Experiments | [SpiderMonkey](spidermonkey.md) executes JavaScript, [Linux](linux.md) boots to a shell on an RV32 emulator, and [llama.cpp](llama.md) has a four-token GGUF inference regression. |

## Decisions from failed runs

- Large functions exhausted memory even with file splitting. Smaller dispatch fragments inside one function and separate Cargo packages let MicroPython execute a generator and catch a Python exception. QuickJS needed a low-memory build of one large group on the development machine.
- Thousands of static data initializers overwhelmed rustc on GoogleSQL. Packing bytes and looping over adjacent constant offsets made the allocator-only crate build. A regression covers overlapping offsets, passive indices and a zero-length segment at the memory boundary.
- Early C++ experiments stopped at legacy exception handlers. Lowering catch chains, delegate and rethrow enabled the full single-thread llama.cpp module. The model reader has to skip empty iovecs before filling later buffers.
- Simultaneous nested Ohm builds can exceed memory. Use `cargo +ohm test --locked -j1 -- --test-threads=1` on a constrained host. The CI workflow uses upstream Cargo, mold on GNU/Linux and separate GitHub-hosted Ubuntu jobs for verification, guests, SDK builds and portability. Cross-target checks verify compilation only.

## Follow-up implementation and measurements

- [Proposal matrix](proposals.md) separates core binary support, text experiments and host integration. The ten new upstream scripts added 744 invocations and 198 negative cases with zero skipped directives. The pinned inputs cover descriptors, wide arithmetic and acquire-release atomics.
- [Component tests](components.md) exercise multiple independently instantiated guests, async tasks, post-return, typed cross-instance channels, cancellation, resource transfer and cooperative waiting.
- [Query execution](large.md) pairs the translated analyzer with a Rust evaluator of resolved scans. The [first translated query suite](https://github.com/mkusaka/igata/actions/runs/52600245251) passed in the full CI matrix. Later tests exercise additional plan nodes, prepared parameter bindings and malformed inputs.
- [Optimization audit](optimization-audit.md) documents sources, semantics and decisions. The [measurements](performance.md) cover compiler scheduling and memory, profile-guided package placement, loop variants, native SIMD and direct comparison with an isolated external translator.
- The release build retains checked memory and explicit trap results. A constant-size fill specialization was discarded when repetitions failed to show a consistent gain. Cold package optimization stays profile-controlled because the smaller executable slowed down one Lua workload.

## Extended verification

- [CPython and SpiderMonkey](https://github.com/mkusaka/igata/actions/runs/52591317105) initialized and executed scripts. The same run passed the GoogleSQL parser and exposed the model reader defect.
- [Model inference](https://github.com/mkusaka/igata/actions/runs/52593709853/job/162741509067), [SVG rendering](https://github.com/mkusaka/igata/actions/runs/52593709853/job/162741508776) and the [SDK lane](https://github.com/mkusaka/igata/actions/runs/52593709853/job/162741508905) passed after the reader and Lua portability changes.
- Three pinned stack-switching proposal scripts added 11 invocations and 50 negative cases. The local Ohm run passed all three. Dedicated tests additionally cover peer switching, one-shot consumption and aggregate saved stack limits.
- The [countdown benchmark](aot.md) compares before and after timings with native Rust and wasm2c. The loop tests vary fuel and compare an unbatched reference for 38,448 inputs. A separate memory-loop prototype was discarded after repeat measurements.

## Cross-module and numerical verification

- Seven additional [pinned scripts](../tests/fixtures/spec-files.txt) contributed 97 invocations and 77 negative cases. They check compact imports, page sizes, descriptor initialization and exact function types. Component validation alone lost type precision through an inexact re-export. The dynamic fallback checks the original definition against the canonical type graph retained by a single validator. The combined core module passes validation again before execution.
- [Directed rounding](../tests/rounding.rs) compares 60 operators with 8,192 cases each against a separate C implementation using the hardware rounding environment. [Flexible vectors](../tests/flex.rs) compare 311 entries with 64 input sets. The FP16 suite also checks that decoder padding consumes no guest fuel.
- An inline leaf moved the next fuel checkpoint past a second store. At fuel four, the ordinary call preserved the first write while the inlined form trapped before it. Restoring the boundary and testing 12,030 outcomes per configuration now checks partial writes as well as return values and remaining fuel across package layouts.
- The [translated GoogleSQL run](https://github.com/mkusaka/igata/actions/runs/52606051559/job/162784106616) built 256 groups and passed all 12 enabled test groups, including 128 differential queries. The separate verify job on that revision caught an outdated decoder-padding assertion. Later commits corrected the assertion and extended the query suite.

## Integration checks after the proposal audit

The [nine-job run](https://github.com/mkusaka/igata/actions/runs/52610914808)
verified the generated Rust together with the SDK, large workloads and the
32-bit table handle regression. It passed 77 pinned scripts with 14,516
invocations and 1,301 negative cases. The translated GoogleSQL build
passed 16 active groups and 38 CLI checks. The opt-in timing test runs
separately. This baseline precedes analytic NULL modifiers and the scalar
GC canonical ABI fixture.

- [Phase validation](../tests/guests/phases.wat) separates starts with
  empty-stack blocks. A result from one start cannot satisfy an argument of
  the next. The host cannot read a retired mutable global through an
  earlier exported function. Each source belongs to one phase and can be
  promoted once at the next boundary.
- [Named type linking](../src/type_link.rs) checks closed layouts against
  their abstract bounds before expansion. The original validation functions
  were visible to numeric references beyond the last source function.
  Removing them preserves the source function count. Field and parameter
  names occupy separate scopes from self references.
- The first single-size fill experiment showed inconsistent results. The
  [later implementation](performance.md) bounds a whole writable prefix,
  retains a check every 64 elements and uses fixed-length stores between
  checks. The external translator still won the isolated fill kernel.

## Binary, database and component interoperability

- [Binary drafts](proposals.md#opt-in-binary-drafts) share the validated
  compiler with WAT. Explicit dialect selection prevents ambiguous integer
  instructions from changing meaning. The text and binary vector suites each
  execute 311 operations with 64 inputs per operation. Binary provider and
  consumer fixtures check type ordering. Malformed inputs exercise section
  boundaries, invalid indices and lane limits.
- [SQL mutations](large.md#in-memory-ddl-dml-and-transactions) run over
  snapshots of typed in-memory tables. A failed statement does not expose a
  partially modified table. Transaction tests include a successful first
  statement followed by a failing statement. MERGE and ALTER use the same
  resolved column identities as queries.
- [GC canonical calls](components.md#gc-canonical-abi) use the validated
  guest heap layout for each core signature. Reference roots are protected
  across nested allocation, host polls and callback scheduling. A direct
  asynchronous result and a callback status have different meanings. Tests
  exercise both, including an explicitly typed task return.
- A [private memory fill](performance.md) can advance the whole funded
  prefix when there is no deadline, worker cancellation token or other
  owner of the cancellation handle. The interruptible path keeps the
  previous polling interval. Isolated comparison with wasm2rs now puts
  both implementations in the same range for this kernel.

## Cross-boundary regression tests

- The [binary suite](../tests/binary_draft.rs) executes all 39 assigned
  string instructions and initializes active and passive table segments.
  A provider exports mutually recursive types at indices 1 and 2. Importing
  them at 0 and 1 checks that name resolution preserves both edges and that
  group counts do not overwrite the consumer's local function type.
- [Function environments](function-env.md) use separate bindings for code
  and data memory. A binary test reads a float from the bound data memory
  and converts it to an integer. A mistaken binding reads the code bytes.
- [SQL tests](large.md) check generated values before key and CHECK
  enforcement. UPDATE FROM rejects ambiguous source rows. Projection
  failure in THEN RETURN rolls back the write. The SQLite comparison
  covers 128 queries, 2,270 rows and 5,018 fields, including empty results.
- The [async borrow regression](../tests/guests/borrow-scope.wat)
  releases a handle before or after task resolution. Both cancellation
  and return must trap on a late release, even if the code would release
  the handle before exiting the core function. Each failure is followed
  by a valid call on the same instance.

## Extended execution and validation

The scope of a passing CI run is the inputs in that revision. Track
implementation work against the individual proposal and workload records.

- [Frozen roots](../tests/frozen_values.rs) share one promotion at a
  phase boundary. Distinct globals pointing at one object retain identity.
  Indirect entry checks the active phase before guest code can run.
- [String type checks](../tests/string_types.rs) compare the four draft
  reference classes and ordinary externref in a 5 by 5 call matrix.
  The binary iterator test also checks all five parameter types.
- [Dynamic functions](function-env.md) capture a snapshot of supplied
  bytes. The six environment index spaces are resolved independently.
  Precompiled matches remain available for frequent bodies.
- [GC adapters](components.md) cover maps, compact Unicode strings,
  memory-free channels, errors and pending result cells. Forced collections
  check that buffered items survive reads and cancellation releases roots.
- [Script execution](large.md) uses the guest parser for statement
  boundaries. Dedicated tests exercise rollback, nested mutations, scoped
  variables, labels and error handlers. Query semantics outside the
  implemented evaluator still require independent tests.
- The [memory loop audit](performance.md#multiple-memories) covers mixed
  address widths and checks the primary and secondary memories independently.

### Cross-feature verification

- [Cooperative workers](../tests/guests/cooperative.wat) now yield from
  inside a core continuation. The [deferred guest](../tests/guests/deferred.wat)
  tail-calls a canonical yield through nested continuations. Both drivers
  check the stack and call-depth limits after recovery.
- Shared graphs and descriptor edges join the [frozen graph tests](../tests/frozen_values.rs).
  The shared case checks rejection of stale pre-promotion handles.
- The [decimal executor](../scripts/workloads/googlesql_decimal.rs) uses
  integer coefficients. A local differential run against Python Decimal
  used seed 71, precision 240 and half-away rounding. For each scale, 1,500
  pairs covered addition, subtraction, multiplication, division, truncated
  quotient and remainder. All 18,000 values or error outcomes matched.
  The wide catalog tests use the actual analyzer for projections and
  foreign keys crossing the one-byte varint boundary.
- The [translation comparison](performance.md#rotate-and-combine-recurrences)
  covers six kernels. The [installation measurements](function-env.md)
  separate repeated dynamic bodies and cache misses. Neither benchmark
  measures execution of an arbitrary SQL workload.

### Integration checks

- [Run 52709671763](https://github.com/mkusaka/igata/actions/runs/52709671763)
  passed nine jobs. The generated GoogleSQL crate ran 86 tests with the
  timing test excluded. An earlier run expected CURRENT_TIMESTAMP to fail.
  The corrected regression checks its resolved type and uses a nonexistent
  function to test errors. The later IEEE changes passed 97 local tests
  against the Wasm analyzer and the prepared-query timing test separately.
- The [component driver](../tests/fixtures/deferred.in) exercises two
  concurrent wait sets and 32 suspended calls to one instance. Task
  admission reserves space before starting host work. A separate test
  exhausts the identifier space and checks that host state never changes.
- The [optimization trial](performance.md#uninterrupted-countdowns-and-contiguous-spans)
  measures six kernels and records variation in unchanged controls. The
  loop and optimizer tests compare results, traps and fuel with scalar paths.

These checks cover specific revisions and fixtures. Track remaining proposal
combinations in [the proposal inventory](proposals.md), canonical shapes
in [component support](components.md) and query operations in
[the workload guide](large.md). A successful run verifies the tested
cases and leaves untested combinations open.

## Cooperative polling and proposal verification

- Generated instances expose `component_start(name, args)` and
  `component_poll(token, cancel)`. Keep each pending token with its instance.
  Polling consumes the token on completion. Cancellation remains requested
  if a host operation returns pending. The blocking invocation API remains
  available. Queued argument copies share a bounded byte budget.
- The [async fixture](../tests/fixtures/async.in) starts 64 callbacks and
  polls them in reverse order with selective cancellation. The
  [cooperative fixture](../tests/fixtures/cooperative.in) exchanges control
  between tasks 2,048 times and verifies stack and handle accounting.
- [Instabox component checks](https://github.com/mkusaka/igata/actions/runs/52718602075)
  exercised 43 cases, including async compact GC maps. An independent
  [proposal run](https://github.com/mkusaka/igata/actions/runs/52718202691)
  covered SIMD, private types, binary decoding and dynamic bindings.
  These checks precede integration. The combined revision still requires
  the ordinary main-branch suite.
- The development executor disconnected during publication. Reassembled
  changes are tested on isolated branches before integration. Continue
  auditing cross-task switching, draft encodings, SQL operator coverage
  and performance on larger workloads independently of CI status.

## Cross-task execution and code size

The dispatcher executes an explicit switch before returning to its caller
and holds a completed peer result for the original token. The cooperative
guest checks 4,096 round trips without external polling between switches.
The [integration run](https://github.com/mkusaka/igata/actions/runs/52724990721)
also exercised all 44 component tests.

Fusing local tee results reduced generated source enough that the
[sharding fixture](../tests/sharding.rs) no longer emitted multiple Rust
packages. The 2,800-addition halves were increased to 6,200 with updated
result checks. Split assertions, fuel checks and the 180,000-byte group
target remain unchanged. [All targets](https://github.com/mkusaka/igata/actions/runs/52727897017)
passed with the larger fixture.

The SQL workload now has its own locked dependencies. Its expanded
operator inventory, geography semantics and graph support remain under
test. The [optimization audit](optimization-audit.md) distinguishes
measured kernels from broader throughput claims.

## Independent integration results

- [Reverse memory loops](https://github.com/mkusaka/igata/actions/runs/52742463371)
  compared 2,268 combinations of offsets, bounds, overlap and fuel against
  scalar loops. [Async dispatch](component-async-audit.md) has a separate
  paired measurement. Neither measurement estimates complete application speed.
- [C imports](https://github.com/mkusaka/igata/actions/runs/52744546109)
  ran alongside component, GC, proposal and optimizer tests. The C adapter
  exercises shared memory, typed globals, traps and C++ callers.
- [SQL integration](https://github.com/mkusaka/igata/actions/runs/52742755450)
  ran the pinned analyzer on V8 for 192 tests including inventory.
  [Generated columns](https://github.com/mkusaka/igata/actions/runs/52745665022)
  and [spatial operations](https://github.com/mkusaka/igata/actions/runs/52744753978)
  have additional focused checks. The translated Rust guest runs separately
  in the large workload job. Function registration, signature checks and
  result correctness are separate criteria.

## Translated guest export selection

[The isolated translated run](https://github.com/mkusaka/igata/actions/runs/52748382898)
failed five identity and clone tests. V8 had access to every export.
The Rust generator retained only methods in a hand-written list.
[Comparing method sets](https://github.com/mkusaka/igata/actions/runs/52751631941)
found seven missing entries and one unused entry. The build now gathers
quoted wasmify method names directly from the Rust workload before
reachability analysis. Keep method names as complete string literals.
The guest tests must run through both paths to verify export selection.

## Extended core and guest verification

The Core 3 profile (`--wasm-profile core3`) checks the cast subtype
restriction before lowering. The default profile also supports custom
descriptors, whose branch rules are less restrictive. The first expanded
[upstream run](https://github.com/mkusaka/igata/actions/runs/52762801198)
executed 237 scripts, 44,578 invocations and 4,301 negative cases.
We count a script only after checking every directive. Script workspaces
are isolated because global fixture state and generated Cargo targets
cannot safely be shared.

For hosts interleaving operations with instantiation, `link_core_store`
returns an ordered list of initializers. Use a fresh instance and call
each present initializer exactly once, in sequence. Access instance
`i` through `i/export` only after its initializer succeeds. The host is
responsible for this ordering. Memory and table minima are checked against
current sizes before applying any segments. A trapping start retains
writes to earlier instances. The ordinary `link_core` API keeps static
minimum checks. See [the staged regression](../tests/core_link.rs).

The generated GoogleSQL [test and CLI run](https://github.com/mkusaka/igata/actions/runs/52766297595)
passed 235 tests with two ignored. An earlier failure was traced to loss
of ARRAY_ZIP_MODE context in an enum conversion error. The regression
now checks the diagnostic as well as rejection of the parameter. V8
serves as an independent fast check of the host evaluator. Release
verification still runs the translated guest.

### Core validation profiles and metadata

The pinned inventory includes the legacy, custom annotation and proposal
directories. The [additional 17 scripts](https://github.com/mkusaka/igata/actions/runs/52774286707)
passed individually. `threads-v1` models the historical single-memory,
single-table validation context. `legacy-eh` checks incompatible opcodes
within an original module, before combining different exception dialects.
Folded handlers are normalized at lexer token boundaries. Use
`igata::validate_metadata` for explicit checks of extended name maps and
branch hints. Custom sections are optional during ordinary compilation.

### Integrated conformance and workload runs

All 297 WAST files under [the pinned testsuite tree](https://github.com/WebAssembly/testsuite/tree/8e2554a5363cfc97c12b99604cde12bd04c4e11c)
and 20 extra proposal inputs ran in the same [317-script job](https://github.com/mkusaka/igata/actions/runs/52777552571).
It checked 59,960 calls and 6,218 negative cases. An earlier run failed
because data1 lacked the spectest memory and global. Adding the actual
provider restored instantiation checks. Disabling incremental compilation
and debug information for disposable guests reduced the observed script
time from 1,489 seconds on the failing 300-script run to 750 seconds on
the passing 317-script run. The input sets differ.

The [translated GoogleSQL run](https://github.com/mkusaka/igata/actions/runs/52781075862)
also passed after integrating VECTOR, VARIANT and geographic type labels.
The [host comparison](https://github.com/mkusaka/igata/actions/runs/52781065822)
and [CLI checks](https://github.com/mkusaka/igata/actions/runs/52781050639)
exercise the same analyzer through V8. Passing these fixtures is not a claim
of general SQL equivalence.

### Native ARM64 execution and paired translator measurements

The [macOS ARM64 job](https://github.com/mkusaka/igata/actions/runs/52806158884/job/163455816666)
at `a0c0f809` passed 33 library tests, five flexible-vector tests, three
SIMD tests and the component start-order and trap test. That selected
component test includes nested values and host re-exports. The run
predates the async start changes. Linux ARM64 needs independent evidence.

The [Ubuntu comparison](performance.md#github-hosted-ubuntu-comparison-with-named-exports)
at `09394e93` matched 18 checksum pairs across six kernels. Arithmetic
timings overlapped across the three rounds.

### Stateful comparisons and guest isolation

On Linux x86-64 with Rust 1.101.0, the compiler at `5b395fac` replayed
4,316 cases with 334 host callbacks against Wasmtime 51.0.0. With seed
6778, the same trace passed in dev, fast-build, balanced, speed and size.
The run included 535 memory bounds traps, 677 table bounds traps, 369
uninitialized element traps and 10 indirect call type mismatches. Counts
refer to the input trace, before repeating it across profiles. The same
trace passed again at `ed426bc9` with compact function metadata and
streamed output.

The 12 snapshot tests and 11 function-environment tests passed. The
translated QuickJS workload ran the closure checks in a 192-way split
build. A disposable branch exhausted its fuel inside the interpreter.
The next branch returned 85 and the original returned 42 after the
second branch freed its JavaScript runtime. The official QuickJS Wasm
also returned 100042 for the bounded loop in a separate V8 instance
without the fuel cap. This tests isolation of the guest interpreter's
state. It does not roll back host I/O.

All 21 enabled C API tests passed with the mold linker installed. The
callback timing measurement is opt-in and was skipped in that run.

### DuckDB initialization and callback coverage

At `58606565`, the [DuckDB-Wasm MVP probe](duckdb.md#data-relocations)
ran core start and verified both feature flag responses in generated Rust.
A fresh guest matched the official worker's entire 16 MiB linear memory
before and after `__wasm_apply_data_relocs`. The relocation changed
57,730 bytes. The reference SQL assertion ran in the official worker.
Guest constructor execution, connection and SQL results still need
independent verification.

At `95962cc7`, 19 tests passed across the invoke, legalized invoke,
relocation, snapshot, table callback and table suites. The
[callback test](../tests/table_callbacks.rs) used a small split guest.
It checked indirect call signatures, fuel exhaustion, and the identity
of callbacks across snapshot branches. The later memory64 and shared
global regression cases at `5ae85b91` and the declared-only callback
case at `11dfa311` passed in the all-target run at `e9989aed`. The
additional quota test at `0c75394b` verified that restoring four callback
definitions into a guest limited to three fails without changing the
live table or invoking the host. A subsequent indirect call still
reached the original callback.

### GoogleSQL build and focused checks

At `5b395fac`, all 256 GoogleSQL group crates compiled. The root Rust
compiler process received SIGKILL before the library and CLI tests ran.
Separate host checks passed 35 floating-point formatting cases and nine
regular expression extraction cases, plus checks of NaN equality, ordering
and extrema. The extraction checks used a small harness with stand-ins for
SQL plumbing and quotas. These checks leave the integrated run open.

At `95962cc7`, the generated root source measured about 6.37 MB, of
which the static function table occupied 5.26 MB. Measuring peak compiler
memory for the same input and profile is necessary to evaluate changes
to that table.

### Measuring generation against the performance goals

The [full-module measurements](performance.md#full-module-generation)
with `5b395fac` ranged from 3.48 to 4.82 MB/s across five workloads,
below the initial 10 MB/s goal. Lua reached 28.77 times its Wasm size
in peak RSS against a target of at most 20 times. At `fdd00692` the
[paired mode](performance.md#pinned-workload-generation) added separate
filtered and full-module reports. The report checker accepted the five
pinned argument lists in a synthetic run.

The release build at `e9989aed` generated both filtered and full-module
reports on Linux x86-64 with Rust 1.101.0. The checker accepted both sets.
The full-module results below are single observations on a busy host.
Use repeated, interleaved runs for comparisons between revisions.

| Input | Wasm MB/s | Peak RSS / Wasm | Rust bytes / Wasm |
|---|---:|---:|---:|
| MicroPython | 9.99 | 15.75× | 11.25× |
| QuickJS | 7.65 | 18.46× | 10.89× |
| Graphviz | 10.14 | 12.88× | 9.68× |
| SQLite | 8.36 | 17.41× | 11.69× |
| Lua | 8.88 | 27.59× | 9.60× |

Only Graphviz reached 10 MB/s in this run. All five outputs were below
30× input size. Lua exceeded the 20× memory target. A separate
[paired staging experiment](output.md#peak-memory-on-the-pinned-lua-module)
reduced Lua peak memory at the default worker count to 26.95×.

### Recipe initialization and packaging

With `b39ede02`, WASI SDK 35 and Rust 1.101.0, the
[URL initializer](build.md#initializing-from-an-upstream-url) produced
the zlib Adler-32 and Lua object-helper recipes. Both built, passed their
locked integration tests and completed offline Cargo package verification.
The zlib archive contained 16 files and the Lua archive contained 17.

The in-memory SQLite recipe initialized at `b39ede02` passed the locked build
checks with WASI SDK 35. The split workspace passed one unit test and
four API tests. With the packaging change at `92054846`, Cargo verified a single-crate distribution from
the same lock in 2 minutes 37 seconds. All four API tests also passed
against the library built from the extracted archive.

At `5edb0d22`, the archives included the runtime's MIT license and
the bundled recipe descriptions. The Adler-32, Lua helper and SQLite
archives contained 17, 18 and 31 files respectively. For all three,
the archived lock matched the recipe lock, the API and Wasm checksums
matched the recorded digests and the generated manifests had no path
dependencies. All six integration tests passed against the verified
package libraries. No crate was published.

### Compact control labels

At `79cfff20`, the translator replayed 4,316 cases with 321 callbacks
against Wasmtime 51.0.0 using seed 6779. All five profiles passed.
The [lowering measurements](performance.md#lowering-storage) show the
separate effect on peak RSS across five pinned Wasm inputs. The Lua
result still exceeds the 20× target.

### WASI directory snapshots

At `5bc8d4f1`, the [core WASI runner](wasi.md) read a nested file
from a directory snapshot and rejected a tree larger than the configured
scratch budget. The CLI checks also rejected a symbolic link inside the
tree, a symbolic link supplied as the root with a trailing slash and a
named pipe. The virtual directory test opened and enumerated an empty
directory, rejected duplicate names and rejected parent traversal.
These checks used stable source trees on Linux. A host modifying the tree
concurrently is outside the scope of this snapshot mechanism.

### Clang API compatibility checks

The [binding extractor](build.md#bindings) was checked with WASI SDK 35
and Clang 23. Moving the same C or C++ declarations between directories
kept anonymous type snapshots identical. Changing a pointer to a value
or changing the enclosing function's return type changed the snapshot.
A trailing forward declaration preserved earlier C fields and C++ enum
members. Separate fixtures detected changes to named and unnamed bit
widths, explicit numeric alignments and an enum initializer inside an
implicit cast. Clang's JSON did not distinguish two numeric packing
limits with the same maximum field alignment attribute.

At `ed058154`, a filtered API still detected an excluded typedef changing
from `unsigned short` to `unsigned long long` in fields, parameters and
direct alias returns. A later alias in a C++ namespace did not change the
earlier function's recorded return type. The compiler library and recipe
suites passed 44 and 10 tests respectively.

### Integrating the outstanding position-independent library changes

The previously isolated changes `3b6b601` (closed-set library linking) and
`3cb0d17` (per-agent TLS and stacks) were reconciled with `b0f955fe`
without the old temporary runner workflows. On Linux x86-64 with Rust
1.101.0, the combined source passed `cargo fmt --all --check`,
`cargo clippy --locked --features components --all-targets -- -D warnings`,
and `cargo test --locked --features components --test dylink -- --test-threads=1`
(5 passed, 1 opt-in test). The opt-in `clang_position` test also passed
with the WASI SDK 35 Clang. These are local checks, separate from the older
isolated branch CI runs.

See [the dynamic-linking limits](dylink.md), particularly raw agent forks,
per-agent allocation lifetime and the supported closed set of modules.
This is not a reproduction of the complete DuckDB/Emscripten host loader;
executing its constructors, SQL and response cleanup in generated Rust
remains open.
