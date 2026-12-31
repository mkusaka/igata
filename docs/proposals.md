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

The explicit `--wasm-profile shared-draft` replays the pinned earlier shared-
everything-threads dialect. Its shared global and shared element initializers
can only read shared globals. Its canonical thread spawn requires a shared
closure taking exactly one i32 and returning no values. The historical
canonical builtins expose ordinary, non-shared core functions; the default
profile retains current builtin signatures. Legacy thread tokens are
normalized at token boundaries, not inside strings or comments.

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

Use [link-dylink](dylink.md) for a closed group of position-independent
C libraries carrying dylink.0 metadata. The linker resolves the dependency
graph and emits a core module for the ordinary Rust backend.

`link_core_store` defers starts and segment application when a host needs
to interleave execution with instantiation. The host calls returned
initializers exactly once in order. Runtime size guards precede writes.
The [growth and trapping start tests](../tests/core_link.rs) exercise
partial initialization and import identity.

Enable `components` and call `igata::component::link_core(&[("source", &bytes)], &consumer)`.
Providers can import earlier providers. The result exposes the final
module's exports and retains the identity of re-exported memories, tables,
globals and functions. The [generated example](../tests/core_link.rs)
mutates memory through a relay and observes the write through an indirect
call. The linker emits a start function that calls each provider in order.
Active segments after the first start use private initializers before the
corresponding module start. The memory64 and table64 test checks that
each start sees the right values and that used segments are dropped. Exact dynamic function re-exports
that lose static precision are recovered even alongside memory, table,
tag and global imports. This fallback requires matching global types,
checks table element identity and applies memory and table limits.
This API does not join already running instances.

## Opt-in binary drafts

```sh
igata compile lanes.wasm --binary-draft flexible-vectors -o lanes
igata compile names.wasm --binary-draft stringref -o names
igata compile dynamic.wasm --binary-draft jit-interface -o dynamic
igata compile client.wasm --binary-draft type-imports --type-provider p=types.wasm -o client
```

The compiler never infers a draft from bytes. Some vector prefixes overlap
integer operations. Old string reference codes overlap GC types, two drafts
use section 14 and the type import kind overlaps exact function imports.
Select one dialect per input. The [decoder](../src/binary_draft.rs) reads
instructions and immediates before printing an intermediate core module with
`wasmprinter`. It resolves draft sites by lexical token, then uses the same
lowering passes as the text compiler. The printer runs only during generation.
The default binary pipeline and the generated project have no printer calls.
This conversion does not retain custom sections, original instruction byte
offsets or source names. Do not reuse offset-based profiles across dialects.

| Mode | Encoding and interpretation |
|---|---|
| [flexible-vectors](https://github.com/WebAssembly/flexible-vectors/blob/5761d26589e0cc130634ff3b9f94d772a746f9b4/proposals/flexible-vectors/BinaryFlexibleVectors.md) | The 311 first-tier assignments use six lane prefixes and unsigned LEB opcodes. Lane immediates are bounds checked. All six types currently target v128. |
| [stringref](https://github.com/WebAssembly/stringref/blob/a64917cd5346f8704e614c4825ebf05737ac5e64/proposals/stringref/Overview.md) | String section 14, all 39 instruction assignments (executed in [binary E2E tests](../tests/binary_draft.rs) including GC arrays and views), function signatures, global literals, active and passive null element segments, locals and views. Decode and check WTF-8 even for unused literals. Expanded literals have a 32 MiB ceiling. |
| [jit-interface](https://github.com/WebAssembly/jit-interface/blob/92ca4e20bd8d3c8cc36b5d84af3a638e5451453f/proposals/jit-interface/Explainer.md) | Section 14 environments with function, table, memory, global, tag and type imports and subopcode 39. Data segments can supply AOT hints. Runtime bodies use the same checked decoder as text input. |
| [type-imports](https://github.com/WebAssembly/proposal-type-imports/blob/13d907c9134c2549d99c8e0025832d577a5b275a/proposals/type-imports/Overview.md) | An initial kind-5 import section precedes defined types. Each external provider may be WAT or a binary with kind-5 type exports. Client indices place imports before local types. The linker relocates recursive definitions, shared layouts and abstract heap references. |

Both compact import forms work with the draft reader. Mixed groups carry
a descriptor per name. Shared groups reuse a single descriptor, including
for vector globals and string-view tables. In type-import mode, group
members consume individual type indices before alias resolution. Binary
providers and nested component cores follow the same rule. Expansion of
repeated module names in compact type groups is capped at 32 MiB.
The [component tests](../tests/component_drafts.rs) follow aliases through
a binary provider and a nested core with both group formats.

The [binary execution suite](../tests/binary_draft.rs) assembles inputs
from bytes and executes the resulting Rust. The [vector matrix](../tests/flex.rs)
runs the same scalar oracle against text and binary forms. Separate tests
cover data bytes, literal indices, operand truncation, bad lane indices,
reserved flags, duplicate sections and invalid reference types.

The [frozen values](https://github.com/WebAssembly/frozen-values/blob/b7328e6b4c1af89157e0739d00f41c8416e7a279/proposals/frozen-values/Overview.md) and
[additional array constructors](https://github.com/WebAssembly/more-array-constructors/blob/21c84a3f41404a074a50d01f2719a2f0247635b8/proposals/more-array-constructors/Overview.md) drafts
do not assign binary opcodes in these revisions. They use their published
text syntax. No private instruction numbers are allocated.

## Text experiments

The following draft extensions use WAT. Keep experimental syntax separate
from the binary input contract. Several use internal typed functions for
validation and compiler-owned call sites for lowering. Ordinary guest strings
and comments are lexed separately from instruction tokens. The draft parsers
support core modules both standalone and inside components. The [composition test](../tests/guests/composed.wat)
uses seven extensions in a single function. Each lowering pass accounts for
the auxiliary functions emitted by subsequent passes when mapping call sites.
The static type provider test also combines a recursive type import with
a string global. The [component suite](../tests/component_drafts.rs)
adds mixed core drafts and executable binary round trips.

- [More array constructors](../tests/guests/constructors.wat) reads slices
  of another array, memory or table. Length is an element count. The
  memory start is a byte address. A field probe checks element subtyping.
  When the element types permit it, [array.new_array and array.copy](../tests/array_heaps.rs)
  copy between shared and private heaps under the shared entity lock.
- [Flexible vectors](../src/flex.rs) fixes the target length at 128 bits.
  Each of the six lane types has the corresponding lane count. Operations
  use ordinary SIMD or explicit lane logic. The [table suite](../tests/flex.rs)
  exercises all 311 entries. A separate validation pass checks draft lane types
  before lowering to v128. Explicitly untyped v128 signatures carry no
  lane information. The call matrix checks all 36 pairs in each encoding. The early binary prefix assignments overlap existing
  integer operations and are intentionally never guessed.
- [Reference strings](../tests/guests/stringref.wat) implements the draft
  string operations for function bodies, including WTF-8, UTF-16, strict
  and lossy UTF-8, codepoint iteration and packed array access. Handles
  use externref transport. Before erasure, an additional validation
  pass assigns separate proxy types to strings, UTF-8 views, UTF-16 views
  and iterators. [Negative tests](../tests/string_types.rs) cover branch
  joins, calls, externrefs and raw binary parameter types. The arena charges UTF-16 units and iterator
  records against a per-instance budget. Global `string.const` initializers run in declaration
  order and use the same arena budget as body literals. The old binary type codes require
  explicit selection of the stringref dialect.
- [Frozen values](../tests/guests/freeze.wat) accepts named freezable and
  frozen types and `ref.freeze`. The runtime validates a graph before
  updating generations, preserving cycles and rejecting stale aliases.
  The implementation requires equal layouts with immutable destination
  fields. Descriptor edges participate in the same traversal as ordinary
  references. The destination must also have a compatible descriptor.
  Shared graphs are promoted under one entity lock. A promotion cannot
  move objects between heaps or invalidate a pinned host reference.
  [Phased globals](../tests/guests/phases.wat) use named functions. The compiler orders starts by phase, freezes source globals
  before running each destination phase and traps later reads or writes
  of retired globals. Named nullable source globals
  default to phase zero and retire at the end of their declared phase.
  Same-type promotion seals the binding and checks for null. Changing to
  a frozen layout additionally validates the graph. Roots converted at
  the same boundary share one traversal through a temporary record, so
  an alias remains an alias. Function, i31 and external references keep
  their bits when the destination removes nullability. Direct calls and
  references to later phases fail translation. For [indirect entry](../tests/frozen_values.rs),
  including tail calls and typed function references, an entry guard checks
  that the target phase has begun. Element segments cannot refer to private
  compiler helpers by index. Ordinary globals may be exported. Freezable
  source globals must remain private.
- [Type imports](../src/type_link.rs) use static type providers.
  `--type-provider records=records.wat` resolves imports from
  `"records"` against named type exports. The linker accepts function, continuation,
  struct and array layouts, including self references and references to other
  imported types from the same provider. For a standalone provider,
  import each referenced public layout. [Provider graphs](../src/type_link/providers.rs)
  can also forward imports across WAT and binary modules. The linker
  checks each intermediate bound, preserves aliases of the original
  declaration and resolves reachable fields across module boundaries.
  Mutually recursive declarations work across providers. A cycle of
  re-exports without a defining type fails during linking.
  Shared imports require matching shared bounds such as `(sub (shared struct))`.
  The linker preserves descriptor pairs and orders supertypes before
  subtypes even for private supertypes or a different client import order.
  The linker includes [reachable private layouts](../tests/private_types.rs)
  from the same provider without exporting them. It relocates numeric
  consumer types, including recursion groups, continuation signatures and
  GC instruction operands.
  The binary pass uses wasm-encoder in the compiler only.
  Contiguous imports with forward references form recursion groups. The
  linker renames references, preserves field names, checks abstract bounds
  and ignores provider code. Imports precede local type definitions.
  The implicit bound is `(sub any)`. Use `(sub func)` for function layouts
  and `(sub cont)` for [continuations](../tests/private_types.rs).
  An abstract provider export such as `(export "Handle" (type extern))`
  satisfies a matching `(sub extern)` import. WAT and binary linking
  substitute the heap type in reference positions, preserving nullability
  without adding a dummy layout. Checks cover top types, bottom types,
  intermediate GC types and separate shared and private heaps.
  Multiple aliases of one exported type share the same identity. Providers
  are selected at build time. There is no host callback to create a new
  nominal type at instantiation.
- [Private value types](../src/private.rs) follow the post-MVP text grammar
  in the [type imports overview](https://github.com/WebAssembly/proposal-type-imports/blob/13d907c9134c2549d99c8e0025832d577a5b275a/proposals/type-imports/Overview.md).
  A defining module can construct `(type $Key (private i32))` values with
  `private.new $Key` and read the payload with `private.get $Key 0`.
  An importing module can pass and test references to the type but cannot
  inspect or construct its payload. The text linker recognizes both
  `(type $Key (export "Key") (private i32))` and a separate export.
  Each group receives a distinct recursion signature to prevent structural
  equivalence. Body validation and runtime cast tests exclude the `eq`
  and `struct` supertypes of the underlying immutable storage. The
  [execution tests](../tests/private_types.rs) include recursive references,
  aliases, same-shaped types from separate providers and malformed accesses.
  A binary client can also import a private WAT provider type as an opaque
  reference. The draft assigns no binary opcodes to private definitions or instructions.
  Igata accepts these spellings in WAT only.
- [JIT interface](../tests/guests/environment_live.wat) supports runtime
  `func.new` bodies in private and shared memory. Named environments bind
  functions, memories, globals, tables, tags and types, including GC
  layouts and continuations. [Phased bindings](../tests/guests/environment_phase.wat)
  check availability even for functions saved across transitions.
  A matching `$code_` data segment lets the translator
  specialize a body ahead of time. Other bytes go through a generated Rust
  validator and register interpreter. Saved functions retain their decoded
  instructions across memory writes and snapshots. See the [function
  environment notes](function-env.md) for limits and instruction coverage.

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
[static library adapter for C11 and C++17](c-api.md). Its source-level
WebAssembly C API subset covers numeric, vector and nullable reference
calls, module loading and type inspection, typed imports and exports
for functions, globals, tables, tags and memories,
execution limits, cancellation and traps for precompiled core modules.

## Drafts in component core modules

The [component tests](../tests/component_drafts.rs) exercise binary16 memory
and SIMD operations, directed rounding, pause, flexible vectors, strings,
array construction, freezing, private values and runtime functions
together. They also select nested definitions with `--extract-core`
after a binary round trip.

The [component reader](../src/component/draft.rs) resolves the component
shell separately and replaces each temporary slot with its core definition
before validation. For helpers without wire opcodes, the intermediate
component carries the source in a custom section. The compiler rebuilds
the core and requires an exact byte match before using the helper
metadata. Generated Rust contains neither that section nor placeholder
modules. The linker validates assigned draft instructions using equivalent
stack effects, relocates memory operands and restores the original
operations without counting padding as guest instructions.

Every instantiation receives its own helper and global indices, private
identities for locally defined types and function-environment bindings.
This matters for two instances of the same module using identical runtime
code with independent mutable globals or tables.

Core modules importing a private type through `--type-provider` share
the identity of the originating declaration across aliases, re-exports
and instantiations. Different definitions in the same provider and
definitions in independently named providers remain distinct even
when their underlying value types match. Only an opaque marker crosses
the import boundary. The importer checks the provider's field syntax
and named type references before erasing the representation. Client
code cannot access the private payload.

Explicit binary modes also apply to core definitions nested in a
component. Select one assignment for the input with `--binary-draft`.
String literals, flexible-vector instructions, function environments
and type imports use their ordinary core formats. All four profiles
also accept assigned binary16 and directed rounding instructions inside
function bodies. The decoder preserves explicit memory indices, offsets
and alignments and relocates array targets alongside other type indices.
Nested cores already lowered by the text reader retain their checked
helper metadata even when a sibling uses an explicit wire profile.
A WAT component can resolve core type imports with `--type-provider`
directly. In binary type-import mode the reader leaves modules without
an initial type import section unchanged. Phase initialization follows
core instantiation order, including delayed active segments and calls
saved across a freeze.
