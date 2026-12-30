# Function environments and runtime bytecode

The [JIT interface experiment](proposals.md) implements `func.new`
with two execution paths. A matching static candidate uses ordinary
generated Rust. Other bodies are validated and decoded from guest memory
at runtime. Both paths work without executable-memory allocation, a host
compiler or extra Rust dependencies. Only guests using this instruction
include the [decoder](../src/dynamic.in).

## Selecting code

The [fixture](../tests/guests/environment.wat) declares a function and
a global in the environment. Candidate bytes use the environment's
indices, starting at zero in each index space. The translator remaps
these to ordinary guest calls and global accesses.

```wat
(module
  (type $ty (func (param i32) (result i32)))
  (memory $m 1)
  (func $double (type $ty) local.get 0 i32.const 2 i32.mul)
  (global $counter (mut i32) (i32.const 7))
  (env $e (func $double) (global $counter))
  (data $code_call (i32.const 8) "\00\20\00\10\00\0b")
  (func (export "run") (param i32) (result i32)
    local.get 0 i32.const 8 i32.const 6 func.new $m $ty $e call_ref $ty)
)
```

Each named `$code_` data segment supplies a complete function body,
starting with the local declaration vector and ending with the final
`end`. There is no body-size prefix. The example loads parameter zero
and calls function zero in the environment. Invoking `run` with 21
returns 42.

The translator deduplicates byte sequences and validates candidates in
one module parse. Each function has its own validator, so malformed hints
do not affect their neighbors. Sites using the same environment and
signature share the translated implementation. Runtime selection searches a static
table sorted first by body length and then by exact bytes. Private code
memory is borrowed through a single checked slice. Shared code is compared
under one lock. A hit retains the target or immutable program, with
no code buffer allocation. Only a miss copies the bytes before releasing
the lock for validation. Both paths charge one
fuel unit per byte at installation. An out-of-bounds range traps.
When no candidate matches, the decoder validates the complete byte
range before publishing a reference. It checks integer encodings,
types, control flow, branch destinations, immediate values and binding
indices. Invalid code traps with `Unreachable` even when the caller
would only save the reference. Memory changes cannot alter a previously
created function.

The runtime stores an immutable instruction array in an instance-local
registry. Every installation gets a distinct reference. When a candidate
matches, the registry stores the index of its translated implementation
and dispatches straight to the compiled function. All matches at a site
share a single registration path. Snapshot and fork clone the registry
with shared immutable entries. Execution uses the ordinary
guest register stack, including the upper vector lanes. Calls to imported
and static functions save an instruction index on the normal frame stack.
The runtime resumes at that instruction after return. Changing code memory
in a host callback therefore has no effect on the suspended body.

### Bound control flow

The [binding fixture](../tests/guests/environment_bindings.wat) exercises
thirty-three candidate bodies with nonzero module indices. The translator
resolves indexed block signatures, reference locals, casts, indirect and
typed tail calls, table access and bulk operations, exception tags and
catch destinations before validation. The same assertions run again
after removing candidate names, including traps for null table entries,
incorrect signatures and out-of-range accesses. An invalid binding in
a candidate disqualifies only that body.

The [GC fixture](../tests/guests/environment_gc.wat) compares generated
and decoded code for structured and packed storage, multibyte array
access, descriptor references, shared entity atomics and typed calls.
A candidate cannot read a private payload through a struct operation.
Rebinding happens before validation, including for acquire-release
loads, stores, read-modify-write operations and fences. Each [phase-guarded](../tests/guests/environment_phase.wat)
atomic access checks the phase before touching storage. Both paths
reject writes to a frozen binding and trap after its source expires.

The [continuation fixture](../tests/guests/environment_cont.wat) covers
every stack-switching instruction, including switch and label handlers,
in both modes. The batch validator shares its nominal type set and
reuses function validation storage. Each specialization lists only
the bound targets named by its `ref.func` instructions, so large
environments need no duplicate declaration list per candidate.

## Repeated installation

Each instance remembers the four most recently decoded byte sequences.
Within a module, occurrences with the same code memory, type and environment
operands share one site, one immutable descriptor and one hint budget.
Separate component instances relocate those descriptors independently.
A hit requires both the same site and an exact match on a coherent copy
of every input byte. This avoids parsing and allocating a second
instruction array. Each successful runtime installation still returns a
fresh function reference and consumes the same fuel and retained-state
budget. The cache retains at most four code buffers. On eviction it
reuses storage for private code and takes ownership of the snapshot
for shared code. Decoded table
operations refer directly to immutable environment metadata.

The [installation benchmark](../scripts/workloads/function_env.rs) creates
12,000 functions per instance. The first workload reuses a 64-byte body.
The second cycles through 4,096 bodies by varying two immediate values,
forcing misses. Each checks the last installed function after timing.

```sh
out=$(mktemp -d)
cargo +ohm run --offline --locked --bin igata -- compile tests/guests/environment_live.wat -o "$out"
cp scripts/workloads/function_env.rs "$out/src/main.rs"
cargo +ohm run --offline --release --manifest-path "$out/Cargo.toml"
```

### Installation measurements

A local Ohm release build compared the decoder at `f7ea825` with the
cache and compact table references at `596d4d7`. The harness linked
both implementations into one process and alternated the order for
21 pairs of samples. Median wall times for 12,000 installations follow.

| Workload | Initial decoder | Cached decoder |
|---|---:|---:|
| Identical bytes | 48.788 ms | 1.703 ms |
| Changing bytes | 56.554 ms | 31.868 ms |

These are installation costs for one guest before the compiled alias
change. The miss path benefited from reusing cache buffers, reserving
space for the first 64 instructions and using references to table
metadata in the decoded instruction format. In separate processes,
peak resident memory for the same two workloads fell from about 87 MiB
to 62 MiB. Separate-process timings on the shared worker varied widely
and sometimes reversed the ordering for misses. The cache provides a
clearer gain for identical bodies.

### Translation measurements

The earlier translator reparsed the complete guest for each candidate.
A synthetic core module contained 500 identity functions, a memory,
one exported installation site and 64 seven-byte hints. Each hint
returned its i32 argument plus a different constant from 0 through 63.
The site used a named empty environment and the ordinary i32 unary
signature. The debug compiler at `d49338f` took a median 5,714 ms for
`igata compile`. Batching validation and grouping the byte comparisons
reduced the median to 370 ms. Each build translated the same WAT into
seven fresh output directories on a shared worker. These measurements
exclude downstream compilation of the generated Rust.

### Compact hint selection

The [comparison script](../scripts/workloads/hint_index.py) takes two
compiler binaries as arguments. Each guest has 64 equal-length hints
in reverse order. All bodies in a set share a prefix and differ in the
penultimate arithmetic immediate. A successful call returns the supplied
argument plus that immediate. The miss case changes the immediate to
a valid value absent from the table. Each workload checks every result.

Instabox [run 52723990956](https://github.com/mkusaka/igata/actions/runs/52723990956)
compared `522ed968` to `749525d5` with the stable Rust toolchain and mold.
The table reports medians over seven pairs in alternating order. Translation
uses a debug compiler. Runtime uses release guests, with 12,000 installations
and calls per sample. Source size sums generated Rust files before adding
the driver.

| Body | Matcher | Source bytes | Translation (ms) | Fixed (ms) | Rotating (ms) | Miss (ms) |
|---|---|---:|---:|---:|---:|---:|
| 7 bytes | Unrolled | 358,113 | 26.195 | 5.681 | 3.537 | 6.378 |
| 7 bytes | Indexed | 323,496 | 17.758 | 1.761 | 1.668 | 1.940 |
| 39 bytes | Unrolled | 401,428 | 50.408 | 9.580 | 5.178 | 11.097 |
| 39 bytes | Indexed | 329,935 | 32.871 | 1.856 | 1.802 | 2.933 |

The fixed case selects the last hint in the old order. Rotating selection
visits all 64 values. These measurements cover the dense, equal-length
case and include removal of the old guest matcher function. They do not
predict speedups for unrelated code or guests without hints.

The [shared-memory run](https://github.com/mkusaka/igata/actions/runs/52726715194)
used the same 12,000 calls and seven alternating pairs, including a locked
byte write on every call. The fixed, rotating and repeated decoder cases for
seven bytes took 2.029, 2.036 and 2.226 ms with an eager snapshot and
2.084, 1.972 and 2.054 ms with lookup under the lock. For 39 bytes these
were 2.088, 2.065 and 3.400 ms versus 2.018, 1.937 and 3.204 ms.
These single-threaded measurements include both improvements and a small
slowdown in the seven-byte fixed case. They do not measure lock contention.

## Memory bindings

An environment can list memory bindings alongside functions and globals.
For example, `(env $e (memory $src 1) (memory $large))` maps candidate
memory indices 0, 1 and 2 to the named source, module memory 1 and the
named large memory. The order inside the environment determines the
indices. Even a load with no explicit memory index requires a binding
for memory zero. The code memory supplied to `func.new` is used for
selection and grants no implicit permission to load or store through it.

The translator preserves each scalar, SIMD or atomic access's target, displacement
and alignment, including 64-bit displacements for memory64. It remaps
both operands of `memory.copy` independently. Address types, alignment
limits and offset widths are checked before a candidate becomes eligible.
The usual runtime bounds checks and growth limits apply when executing it.

Multibyte array addresses instead carry a type binding and consume the
array reference before the byte address. Scalar, SIMD and lane operations
can span packed or unpacked elements. The runtime checks bounds before
writing any byte, rejects stores to immutable arrays, and uses the shared
entity lock for shared array types.

## Types, tables and tags

The six [environment import kinds](https://github.com/WebAssembly/jit-interface/blob/92ca4e20bd8d3c8cc36b5d84af3a638e5451453f/proposals/jit-interface/Explainer.md#environment-section)
have independent index spaces. For example, `(env $e (tag $problem)
(func $inc) (type $word $pair) (table $bound))` binds one tag,
one function, two function types and one table. The first table,
tag, function and function type each have environment index zero.

The runtime uses type bindings for parameterized and multi-value blocks,
loops, conditionals, typed reference calls, aggregate layouts and indirect
calls. An indirect call takes its table
and type from the environment. It rechecks the selected function's
signature at runtime. The interpreter also handles indirect tail calls,
table size, typed reference table reads, writes, growth, copy and fill.
A throw maps its tag back into the module, so an enclosing compiled
handler sees the same payload as for a direct throw. The runtime supports
`try_table`, tagged and catch-all handlers, exception references and
`throw_ref`. Legacy `try`, `catch`, `catch_all`, `delegate` and `rethrow`
use the same exception store. Each active catch keeps its exception in
a protected register below its operands. Each call records the handler
chain at its instruction index. A callee that throws can resume the matching handler in the parent,
including when that callee uses static guest code.

## Phased bindings

[Phased modules](../tests/guests/environment_phase.wat) can declare
function environments before or after the first phase annotation. Each
global binding retains its original index, mutability and availability.
Reading or writing a freezable source is valid only during its owning
phase. A frozen destination becomes a non-null, immutable binding when
the transition completes. Checks occur on access, so a function saved
in a table cannot keep accessing retired storage. This includes atomic
instructions and precompiled matches. Calls into later phases check
availability at the target entry. The probes reject numeric bindings
to generated clock globals and private helper functions.

## Runtime heap values

The [aggregate decoder](../src/dynamic_gc.in) uses the enclosing module's
canonical identities and subtype graph. Type bindings can select guest
functions, continuations, structs and arrays. The interpreter checks field mutability,
packed widths, typed table access, signed and unsigned reads, and reference
casts before execution. It supports nullable and exact concrete types,
null and cast branches, i31 values, custom descriptors and descriptor
identity tests. Allocations, including those in shared layouts, use the
same heap as the translated functions. Automatic collections trace live
registers in the current frame and suspended callers.

The [function-reference fixture](../tests/guests/environment_exact.wat)
covers exact and ordinary function imports alongside locally defined
functions. A `ref.func` preserves exactness for local definitions and
explicit exact imports. Tail calls and implicit empty `else` arms accept
results that are subtypes of the declared results. For `br_table`,
destinations can have distinct reference types with equal arity as long
as each accepts the actual operands. Both execution paths check the
reverse direction and reject a narrower target for an erased value.

Exact heap types carry an unsigned index after the exact tag. Ordinary
concrete heap types use signed 33-bit encodings. The same fixture binds
index 64 to check both forms and rejects padded abstract tags. For a
descriptor cast, the target type controls result exactness. An exact
descriptor operand alone cannot narrow a plain target. The
[descriptor tests](../tests/fixtures/environment_gc.in) also exercise
this distinction on branch labels and a null bottom reference.

## Stack switching

The [continuation decoder](../src/dynamic_cont.in) validates bound function
types, partial application, tag payloads and handler destinations when a
function is created. It resolves resume tables into immutable arrays that
suspended frames and snapshots can share. Dynamic and translated functions
use the same one-shot continuation store, stack quotas and exception path.
The [stack switching test](../tests/fixtures/environment_cont.in) runs
each combination of dynamic and translated producers and handlers. It
covers suspension, switching, resumption with a tag or exception reference,
invalid targets, nulls and reuse.

## Validation and limits

The input language profile applies equally to both execution paths. A
candidate using a disabled instruction is still legal as data. The
compiler excludes its target from the hint table without changing other
indices, and installing those bytes traps during validation. The
[profile test](../tests/proposals.rs) compares matching hints and
unseen variants with an extra nop under all three profiles.

The `--relaxed-dead-code` option also applies to newly supplied bodies.
A dead arm can discard its operand types before each instruction, even in a
nested block. A sibling `else` or exception handler resumes its own checks.
Invalid local, function, tag and branch indices still reject installation.
The default remains strict. [Both configurations](../tests/proposals.rs)
execute the same runtime input bytes.


- Bindings may use names or indices. The translator checks bindings
  even when no instruction uses their environment. An unused environment
  requires no code memory and leaves no generated functions. Numeric function bindings may
  not point at the generated site helpers. Numeric type bindings are
  checked against the original declarations before helper signatures
  are added. Missing bindings fail the
  module. A candidate referring outside the declared environment is
  ineligible at that site.
- Candidate bodies support up to 256 additional scalar, vector or reference locals,
  constants, all i32 and i64 integer arithmetic and comparisons, shifts,
  rotates, bit counts and sign extension. The f32 and f64 operations
  include comparisons, arithmetic, rounding, trapping and saturating
  conversions, promotion, demotion and bit reinterpretation. Constants
  retain negative zero, subnormal values and NaN sign and payload bits.
  Both execution paths accept all 60 directed rounding instructions, both
  binary16 memory operations and the 35 packed binary16 instructions.
  The [binding driver](../tests/fixtures/environment_bindings.in) compares
  each result, including every output lane, with the arithmetic helpers
  used by translated functions.
- SIMD and relaxed SIMD use the same lowering as static guest functions.
  Lane immediates, constants and shuffle masks survive remapping. Atomic
  operations use the ordinary threads implementation, including fences,
  read-modify-write operations and wait/notify on shared data memory.
  Managed atomics on globals, tables, struct fields and array elements
  hold the entity lock across the entire operation. Shared code memory
  uses a single coherent snapshot.
- Control includes indexed multi-value blocks, loops, conditionals,
  branches, branch tables, select, return, direct and indirect tail calls,
  typed reference calls, exception tags and handlers. Direct calls, global accesses, scalar memory loads and stores,
  memory size, growth, copy and fill use the declared environment.
  The translator validates each body under the site's requested signature.
- The compiler specializes at most 64 site/body pairs with up to 4,096
  bytes per hint. It skips excess hints. Runtime bodies can use up to
  65,536 bytes. Runtime signatures and locals accept scalar and vector
  types and reference types. Non-nullable locals require
  definite initialization before they can be read, with writes scoped
  to the current block or conditional arm.
  The runtime accepts up to 50,000
  parameters and locals combined. It supports wide arithmetic, memory
  discard, pause and explicit atomic ordering. The memory lock provides
  stronger ordering for acquire and release operations. The draft has no
  import kind for an environment, data segment or element segment.
  A nested `func.new` and segment-index instructions therefore have no
  valid target and fail validation.
- Runtime decoding charges one fuel unit per byte. Each executed instruction
  and the final return charge a unit. Live register and call frames obey
  normal limits. Retained decoded programs cost the input length plus one
  unit per definition and per nullable local against a separate budget of
  `max_stack_values`. A precompiled installation consumes one registry unit.
  Entries live for the instance lifetime, including dropped references.
  Exhausting the budget traps with `ResourceLimitExceeded`.

## Verification

The [operator audit](../src/function_env.rs) gets its expected catalog
from `wasmparser::for_each_operator!` and probes wire codes independently.
With wasmparser 0.264 it checks 628 variants. Each of 619 representable
operators must round-trip through candidate translation and WAT encoding
with the same opcode and operands. Eight instructions need data or
element indices, which have no environment binding. The remaining
multi-result select variant is invalid in this version. All nine must
fail candidate translation. This checks encoding coverage separately
from the type, control-flow and execution tests.

```sh
cargo +ohm test --locked -j1 --lib function_env
cargo +ohm test --locked -j1 --test proposals function_environments
cargo +ohm test --locked -j1 --test binary_draft environment
```

The [driver](../tests/fixtures/environment.in) checks mutation of every
byte of a ten-byte body, saved references, mutable global state, malformed
bodies, invalid types, integer traps, signed extrema, and fuel exhaustion
in a candidate loop. The [numeric fixture](../tests/guests/environment_numeric.wat)
and [driver](../tests/fixtures/environment_numeric.in) cover floating-point
signatures and bit patterns, conversion traps, memory remapping, growth
limits, invalid bindings, 64-bit displacements and out-of-bounds writes.
Each of these two fixtures exercises 21 bodies across three sites.
The [SIMD and threads fixture](../tests/guests/environment_simd.wat)
adds 19 candidates at a separate site. Its [driver](../tests/fixtures/environment_simd.in)
checks vector lane access, a shuffle, relaxed swizzle and invalid lanes.
It also checks global stores when a scalar producer reuses a V128 slot.
The scalar global's upper half is zero, and the vector global keeps both halves.
Four agents perform 1,024 atomic increments. The test verifies every
returned old value and the final word, then checks timeout, wait and
notification on the same bound memory. The binary draft tests separately
exercise numeric indices.

Unit tests re-encode the generated WAT and compare bytes for 66 integer
operations, 70 floating-point operations, 27 scalar and bulk memory
operations, 236 SIMD operations, 20 relaxed SIMD operations and 67
threads operations. The translator uses the wasmparser visitor table
to identify supported instructions and immediates. The tests check that
the derived text mnemonics encode the original instructions.
Floating-point constants cover every exponent, both signs and four
significands per exponent, for 18,432 bit patterns across both widths.

The [host-fed guest](../tests/guests/environment_live.wat) contains no
candidate bytes. Its [driver](../tests/fixtures/environment_live.in)
installs new functions, calls through a table, checks type errors, mutates
code memory in an import, forks and restores snapshots, rejects malformed
bodies at installation and interrupts a runtime loop. The other three
drivers also run with all candidate names removed in sharded builds,
forcing the runtime path on identical inputs.

The [binding guest](../tests/guests/environment_bindings.wat) maps
environment index zero to nonzero outer indices and tests exception
handling, typed blocks and table operations. The [shared memory driver](../tests/fixtures/environment_shared.in)
changes two bytes under the memory lock while repeatedly creating
functions and checking for torn snapshots. It forces cache eviction and
verifies that invalidating guest memory cannot change a previously saved
definition. Pass `--shared` to the hint benchmark for this memory mode.

The [runtime heap test](../tests/fixtures/environment_gc.in) passes
references across typed static and dynamic calls. It checks custom
descriptor identity, both branch directions, packed arrays, shared
layouts, nominal private values and wrong-type rejections, then forces 200 collections with
a reference reachable from a global. Four worker instances also add to
a shared counter using the same runtime function.
