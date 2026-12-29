# WebAssembly proposal coverage

This inventory follows the [WebAssembly proposals list](https://github.com/WebAssembly/proposals)
reviewed on 2026-12-30. A passing example establishes behavior for that
input. Proposals change, some drafts conflict with today's byte assignments,
and the test matrix is smaller than the complete cross-product of features.
The [engineering record](progress.md) tracks work by use case instead.

## Input and validation

Use `igata compile INPUT -o OUTPUT` with a binary module or WAT. The
default profile is `full`. The optional `--wasm-profile scalar` disables
SIMD and relaxed SIMD. The conservative `--wasm-profile deterministic`
excludes floating point, relaxed SIMD and threads. It cannot constrain host
I/O, deadlines or resource exhaustion. These are experimental input
[profiles](https://github.com/WebAssembly/profiles). The unrelated
`--profile` option chooses Cargo optimizations for the resulting Rust project.

| Proposal or feature | Translation and execution | Evidence |
|---|---|---|
| SIMD and relaxed SIMD | Portable packed and scalar lanes, optional SSE2 or NEON, v128 globals and host parameters and results | [Runtime](runtime.md), [native comparisons](../tests/native_simd.rs) |
| Memory64 and table64 | Wide indices, mixed memories and tables, address-width failure results. Native allocation limits still apply. | [Core guest](../tests/guests/proposals.wat) |
| Custom page sizes and memory control | One-byte and 64 KiB pages, checked growth, discard and page accounting | [Proposal tests](../tests/proposals.rs) |
| Compact imports | Grouped imports with per-item or shared signatures. Function index order survives expansion. | [Host checks](../tests/fixtures/proposals.in) |
| Extended constants, numeric data in WAT | Typed constant expressions and little-endian numeric initializers | [Core guest](../tests/guests/proposals.wat) |
| Wide arithmetic | Signed and unsigned wide multiplication, 128-bit carry and borrow | [Upstream runner](../scripts/spec.sh) |
| Typed references, GC and custom descriptors | Tracing, object identity, descriptor lookup, exact equality casts and branch forms. JS prototype integration belongs to a JS embedder. | [Heap tests](../tests/gc.rs), eight pinned descriptor suites |
| Multibyte array access | Byte offsets on arrays, including accesses spanning packed fields and vector values | [Core guest](../tests/guests/proposals.wat) |
| Tail calls, exceptions and stack switching | Explicit register stacks, one-shot continuations, tag identity and unwinding | [Runtime](runtime.md) |
| Threads, acquire-release atomics and shared-everything threads | Shared memory, wait and notify, stronger lock ordering for atomics, pause, shared globals, tables, structs and arrays | [Threads](threads.md), [shared state](../tests/guests/entities.wat), upstream atomics |
| Extended names and compilation hints | Inspect names and offsets, map hot functions, retain semantic checks for speculative targets | [Metadata](metadata.md) |
| Relaxed dead code validation | Opt in with `--relaxed-dead-code`. The compiler checks structural constraints and immediates even in dead frames. | [Strict and relaxed cases](../tests/proposals.rs) |
| FP16 | Binary and text forms for two scalar memory instructions and 35 vector operations. Round-to-nearest, ties-to-even conversion. | [All 65,536 half encodings](../tests/half.rs) |
| Rounding variants | 60 scalar instructions in binary and text. Compare exact products, quotients and square-root residuals with integer significands and use error-free summation for additive residuals. | [Directed results](../tests/fixtures/rounding.in) |
| Component Model | Core linking, nested instances, starts, resources, WIT, canonical async tasks, callbacks, cancellation, streams, futures, wait sets and cooperative threads | [Scope and ABI limits](components.md), [generated guest tests](../tests/component.rs) |

The binary compatibility pass recognizes unsupported scalar and SIMD
operators at decoded instruction boundaries. It preserves offsets while
validating equivalent stack signatures. The emitter uses the recorded
operations. Synthetic instruction bytes must never be folded, merged with
ordinary bodies or optimized into a different memory access. See the
[collision test](../tests/optimizer.rs). Synthetic padding is excluded from
instruction indices and fuel charges. Bodies without experimental operations
remain eligible for deduplication and ordinary constant folding.

## Core module linking

Enable `components` and call `igata::component::link_core(&[("source", &bytes)], &consumer)`.
Providers can import earlier providers. The result exposes the final
module's exports and retains the identity of re-exported memories, tables,
globals and functions. The [generated example](../tests/core_link.rs)
mutates memory through a relay and observes the write through an indirect
call. Static linking rejects starts because moving them past later data
segments can change observable state. Exact dynamic function re-exports
that lose static precision are recovered even alongside memory, table,
tag and global imports. This fallback requires matching global types,
checks table element identity and applies memory and table limits.
This API does not join already running instances.

## Text experiments

The following draft extensions use WAT. Keep experimental syntax separate
from the binary input contract. Several use internal typed functions for
validation and compiler-owned call sites for lowering. Ordinary guest strings
and comments are lexed separately from instruction tokens. The draft parsers
support standalone core modules. The [composition test](../tests/guests/composed.wat)
uses seven extensions in a single function. Each lowering pass accounts for
the auxiliary functions emitted by subsequent passes when mapping call sites.
The static type provider test also combines a recursive type import with
a string global. Draft operators in component WAT and round-tripping
draft binary encodings are outside these tests.

- [More array constructors](../tests/guests/constructors.wat) reads slices
  of another array, memory or table. Length is an element count. The
  memory start is a byte address. A field probe checks element subtyping.
  Different heap namespaces cannot be combined by `array.new_array`.
- [Flexible vectors](../src/flex.rs) fixes the target length at 128 bits.
  Each of the six lane types has the corresponding lane count. Operations
  use ordinary SIMD or explicit lane logic. The [table suite](../tests/flex.rs)
  exercises all 311 entries. The implementation erases the lane type to v128
  for core validation. The early binary prefix assignments overlap existing
  integer operations and are intentionally never guessed.
- [Reference strings](../tests/guests/stringref.wat) implements the draft
  string operations for function bodies, including WTF-8, UTF-16, strict
  and lossy UTF-8, codepoint iteration and packed array access. Handles
  use externref transport. The core validator cannot distinguish the view
  types from each other. The arena charges UTF-16 units and iterator
  records against a per-instance budget. Global `string.const` initializers run in declaration
  order and use the same arena budget as body literals. Old overlapping
  binary type codes are unsupported.
- [Frozen values](../tests/guests/freeze.wat) accepts named freezable and
  frozen types and `ref.freeze`. The runtime validates a graph before
  updating generations, preserving cycles and rejecting stale aliases.
  The implementation requires equal layouts with immutable destination
  fields. It rejects pinned objects, shared layouts and descriptors.
  [Phased globals](../tests/guests/phases.wat) use named functions and
  direct calls. The compiler orders starts by phase, freezes source globals
  before running each destination phase and traps later reads or writes
  of retired globals. Named nullable source globals
  default to phase zero and retire at the end of their declared phase.
  Same-type promotion seals the binding and checks for null. Changing to
  a frozen layout additionally validates the graph. The phased subset
  rejects indirect calls, global exports and forward phase references.
- [Type imports](../src/type_link.rs) use static type providers.
  `--type-provider records=records.wat` resolves imports from
  `"records"` against named type exports. The linker accepts closed
  function, struct and array layouts, including named self references.
  It renames the self reference to the imported name, checks abstract
  bounds and ignores provider code. Imports precede local type definitions.
  The implicit bound is `(sub any)`. Use `(sub func)` for function layouts. It exposes concrete layouts after linking. It does not
  implement dynamic type identity, private definitions or mutually recursive
  type linking.
- [JIT interface](../tests/guests/environment.wat) uses a finite AOT
  specialization of `func.new`. Declare a named environment with function
  and global bindings. Each data segment named with a `$code_` prefix
  supplies one candidate body, including the local declaration vector and
  final end opcode. The emitter checks register types, remaps only permitted
  references and validates candidates before producing Rust. Runtime lookup
  checks the memory bytes and length. An unknown or invalid body traps.
  The subset includes integer locals, arithmetic, control and direct calls.
  The compiler limits candidates to 4 KiB each and 64 site/body combinations.
  Shared code memories, arbitrary runtime code and dynamic environments
  require a different execution tier.

## Host-facing proposals

[JS string, primitive and text encoding builtins](strings.md) are optional
host adapters. Use `igata reflect INPUT` to print JSON descriptors for core
imports and exports, including signatures, limits and mutability.

```sh
igata reflect guest.wasm --esm > guest.mjs
```

The [ES module adapter](../src/reflect.mjs) exports `descriptor` and
`bind`. Supply the matching precompiled `WebAssembly.Module` and explicit
imports for interoperability testing. To opt into JS Promise Integration,
pass `{ suspend: [["host", "read"]], promising: ["run"] }` as the third
argument. The [Node test](../tests/reflect.rs) checks synchronous loading,
missing imports, promise fulfillment and rejection where JSPI is available.
The adapter uses no dynamic JS compilation and performs no implicit fetch.
The browser controls CSP and native Wasm module resolution. This adapter
does not change browser policies or invoke the generated Rust crate.
Native Rust applications need no JavaScript engine.

For native embedding, `igata capi INPUT -o DIR` generates a standalone
[static library adapter for C11 and C++17](c-api.md). Its scalar subset
of the WebAssembly C API covers typed function calls, result vectors,
traps and instance lifetime for precompiled, import-free core modules.
