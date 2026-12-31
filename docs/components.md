# Components, WIT and WASI 0.2

The `components` feature adds static component linking to the compiler. The
`wit` feature includes it and adds interface decoding and printing. Neither
feature adds a Wasm engine to generated projects.

## Run a component

From the repository root with Ohm, mold and a warmed dependency cache:

```sh
cargo +ohm build --locked --features wit
target/debug/igata wit tests/guests/component.wat
target/debug/igata component tests/guests/component.wat utf16 'λ and 🐈'
target/debug/igata component tests/guests/async.wat pause 37
target/debug/igata compile tests/guests/component.wat -o target/example-component
cargo +ohm build --offline --manifest-path target/example-component/Cargo.toml
```

`igata wit INPUT` prints the reconstructed world and its referenced packages.
The reader accepts text or binary components and binary WIT packages. It
omits documentation comments. The generated guest does not need wit-component
or wasm-encoder.

WIT worlds cannot export individual type declarations. When the binary
exports a resource or other type directly, the printer places that type
and the functions using it in an inline `bindings` interface. The name
gets a numeric suffix if needed. Other functions stay at world scope.
A signature using both a local type and an imported world resource shares
that resource through a named `imported-types` interface. These groupings
only affect the reconstructed text. Runtime calls keep their original names.

`igata component INPUT` invokes a versioned `wasi:cli/run@0.2.x#run` command.
Give a second positional argument to select a root function or
`interface#function`. The remaining positional arguments are parsed as
scalars, strings or UTF-8 bytes according to the signature. For nested values
use the library. Guest arguments and environment variables must be supplied
explicitly with `--arg` and `--env KEY=VALUE`. Standard input can come from
`--stdin TEXT` or `--stdin-file FILE`. The runner passes through limits on
fuel, pages, call depth, captured output, deadlines and process runtime.
Profile collection is currently specific to the core runner.

## Embed the generated crate

```rust
use igata_guest::{component, ComponentValue as V, Instance, Limits, Trap};

fn example() -> Result<(), Trap> {
    let mut guest = Instance::new(component::Preview2::default(), Limits::default())?;
    let input = V::String("text".into());
    let result = guest.invoke_component("utf8", &[input.clone()])?;
    assert_eq!(result, Some(input));
    Ok(())
}
```

`component::exports()` lists the callable names. Implement `Host::canonical`
to supply your own imports. It receives interface and function names and
owned, checked argument values by slice. Return `Ok(None)` for a void function.
Core imports still use `Host::call`. Handlers are trusted capabilities and
must bound their own allocation, latency and effects. The [fixture](../tests/fixtures/component.in)
shows both a custom import and a WASI host.

| WIT type | ComponentValue representation |
|---|---|
| Signed or unsigned integers | Signed or Unsigned, range checked on lowering |
| Float, bool, character, text | F32, F64, Bool, Char, String |
| list of u8, other list | Bytes, List |
| Record, tuple or fixed-length list | Product in declaration order |
| Map | List of key-value Products in iteration order |
| Stream | A readable Handle or a finite input List |
| Future | A readable Handle or a ready input Case(0, Some(value)) |
| Error context | String containing the diagnostic message |
| Variant, option, result, enum | Case with zero-based discriminator and optional payload |
| Flags | Unsigned bitmap, up to 32 flags |
| Resource | Handle scoped to the host instance |

## What is linked

1. Validate the complete component. Track core definitions, instances,
   aliases, imported functions, typed canonical lifts and lowers separately.
2. Resolve each core import to a specific earlier definition or lowered
   callback. A multi-module index remap preserves shared references to the
   same memory, table and function. This lets a Rust toolchain's indirect
   lowering shims and table fixups run alongside the application.
3. Revalidate the fused core through the ordinary Igata pipeline. Keep the
   guest implementations of allocation and post-return cleanup reachable.
4. Emit canonical adapters. They handle direct parameters, an
   indirect argument record above 16 flat values, indirect multi-slot results,
   nested memory layouts and UTF-8, UTF-16 and compact Latin-1/UTF-16 strings.
   Nested allocation saves caller state, shares the fuel budget, protects
   suspended GC references and prevents callbacks from the allocator.

The component validator and standalone compiler use the same core proposal
flags. A [two-module fixture](../tests/guests/component-core.wat) combines
compact imports, byte pages, discard, array memory arguments, ordered
atomics, wide arithmetic, legacy exceptions and custom descriptors. It
places a separate memory in the provider to exercise relocation.

The compiler bounds expanded type descriptions and rejects unsupported
instructions. Memory pointers, alignment and lengths are checked before
access. The lifting budget is 16 MiB per imported argument set or exported
result. This is a logical budget, independent of the runtime memory cap.
Adapters require private memory. Core code can also use separate shared
memories. Resource representations can be i32, i64 or a non-null GC (ref any).

### GC canonical ABI

Canonical `gc` lifts and lowers support scalar integers, floats,
booleans, characters, enums and flags. The validator infers the core
signature for a lift. [Draft GC lowers and builtins](../tests/guests/gc-infer.wat)
can omit `core-type`. During validation the compiler derives core types from
the component signature, including recursive variant groups, string and list
arrays, spilled arguments, mutable async result cells and channel buffers.
These private modules are never instantiated at runtime. Explicit `core-type`
options remain available for the pinned dialect. The binary reader gives
that grammar priority. If a canonical section fails to parse, the reader
also checks the draft's bare `0x08` GC option at canonical option positions.
[Records and tuples](../tests/guests/gc-flat.wat) can flatten recursively
into core parameters and multi-value results, including nested string
references and `task.return` arguments. Fixed lists and variant payloads
stay in the heap. The compiler validates each core slot and emits the
field grouping once per binding. The direct core signature supported by
wasmparser 0.264 remains available. The [scalar guest](../tests/guests/canonical-gc.wat)
calls a host function with 17 arguments and no linear memory.

The [reference guest](../tests/guests/gc-refs.wat) uses concrete core
arrays for strings and lists, structs for records and tuples, and opaque
external references for error contexts. Resources use tagged external references backed by the component's
handle table. Readable channel ends accept i32 indices and the earlier
external-reference layout, both in flat signatures and inside objects.
Enum and flag fields support packed i8 and i16 storage. Lifting a heap
field rejects a boolean other than zero or one and set bits beyond the
last flag. Flat slots retain the canonical ABI's permissive bit rules.
The compiler resolves each field and argument type after the core linker
relocates module indices. UTF-8 strings use byte arrays and UTF-16 strings
use arrays of 16-bit units. Null objects, malformed strings and fixed-length
arrays of the wrong size trap. The [driver](../tests/fixtures/gc-refs.in)
forces collections while constructing nested arrays under a 48-slot limit.

[Large argument lists](../tests/guests/gc-spill.wat) can use a single
reference to an immutable argument struct beyond 16 flat parameters on a
lift or synchronous lower, or four on an async lower. Packed integers occupy i8 or i16
fields. Validation checks field order, widths and mutability, and
requires a final private struct in its own recursion group. The optional
result cell follows this struct on an async lower.

An [async GC lower](../tests/guests/gc-subtask.wat) with a result cell
returns the packed subtask status immediately. The extra argument is a
reference to a final struct with one mutable field, nullable for reference
payloads. A unit result omits the cell. The scheduler traces pending
cells across collections, polls host calls or child components, transfers
borrowed resources and delivers completion or cancellation via waitable
sets. The [driver](../tests/fixtures/gc-subtask.in) issues two simultaneous
calls and checks that the second can complete before the first. It also
forces collection before cancellation and verifies release afterwards.

[Array constructors](../tests/guests/gc-array.wat) allocate immutable or
mutable arrays from another array, linear memory or a core table. The WAT
forms are `canon array.new-array`, `canon array.new-memory` and
`canon array.new-table` with destination and source indices. These
correspond to draft binary opcodes 0x43 through 0x45. Source offsets
count elements for arrays and tables and bytes for memory, including
unaligned reads. Lengths count elements. Validation checks storage
compatibility and picks the address width of the aliased memory or table
before checking imports. The runtime uses the core GC constructors and
traps on null references or out-of-bounds slices.

Memory-free [waitable sets](../tests/guests/gc-wait.wat) use
`(canon waitable-set.wait gc)` and `(canon waitable-set.poll gc)`.
Both return three i32 values, the event code, handle and payload.
[The draft binary format](https://github.com/WebAssembly/component-model/pull/773)
assigns 0x46 and 0x47 to these operations. The parser handles them only in
canonical function sections. The WAT loader skips comments and strings.
The WIT command preserves the component interface for these operations.
The [async compact map guest](../tests/guests/gc-async-map.wat) parks
32 concurrent export calls. Each call spills five parameters into one GC
object, waits for a host result with 17 fields and returns it through
`task.return`. Its [driver](../tests/fixtures/gc-async-map.in) resumes
calls in reverse order and collects before each poll.

The direct-result `async gc` signature from wasmparser 0.264 remains
available. Without a packed status slot, cooperative callers park the core
register range until the host or nested component replies. See the
[direct GC tests](../tests/guests/gc-direct-poll.wat) for tail calls,
cancellation, backpressure and result validation.
A GC `task.return` can infer its core type from its result declaration. The runtime lifts
the value immediately, including reference payloads. GC callbacks require
a single core `i32` control result and must finish via `task.return` or
cancellation. A [stackful lift](../tests/guests/gc-lift.wat) may return
no core values and deliver a component result via `task.return`. The same
guest returns strings through a callback, whose control status is
independent of the component result type. When the pinned validator
requires a direct core result, an internal linear adapter preserves the
declared component signature during validation. The compiler checks the
original core parameters, callback signature, control result and options
separately. Only the original guest runs.

The [reference guest](../tests/guests/gc-refs.wat) yields to
a callback before completing and also explicitly returns a string. The
[async guest](../tests/guests/async.wat) uses explicit GC core signatures
on error-context and channel operations. Specifying a memory retains the
pinned validator's linear buffers.

[Memory-free GC builtins](../tests/guests/gc-channel.wat) use string arrays
for error messages, immutable arrays for stream writes, mutable arrays for
stream reads, a direct future value for writes and a single mutable field
for future reads. Each stream request includes an element offset and
length. The runtime checks both before queuing the request. Queued buffers
remain collector roots, including while their owner is parked. A
[regression test](../tests/fixtures/gc-channel.in) collects between partial
reads and transfers a string from a UTF-8 writer to a UTF-16 reader.
GC-to-GC transfers retain immutable references across matching encodings.
[Direct future writes](../tests/guests/gc-future-bits.wat) unpack narrow
storage into flat i32 arguments. Bool and flags with at most 16 labels use
flat conversion. Wider flags require a valid GC bit pattern.
Numeric GC streams copy between checked heap slices in bulk. The regression
test transfers 500,000 bytes without building per-element host values.

Canonical lowering writes scalar fields without a temporary vector per
element and transfers the finished allocation to the heap. For example,
an array of 4,096 items avoids a second 65,536-byte field allocation and
copy. The [heap test](../tests/gc.rs) checks allocation identity, header
accounting and the original quota boundary. Numeric lists and host stream
reads check the whole GC slice once and dispatch on its element type once
per batch. The [scalar guest](../tests/fixtures/canonical-gc.in) checks all
65,536 signed 16-bit values, negative zero, NaN and an overflowing item.

The pinned validator always requires linear memory for those builtins.
A [validation-only module](../src/component/gc_builtins.rs) supplies
function types to validate the surrounding imports, aliases and instances.
The compiler separately checks each builtin's core type, storage width,
mutability, channel type and options. The module is never emitted or run.

The [draft GC ABI](https://github.com/WebAssembly/component-model/pull/773)
passes compact Latin-1/UTF-16 strings through a private `(ref array)` or
`arrayref`. The [compact guest](../tests/guests/gc-compact.wat) checks the
concrete type at runtime. Lowering uses an immutable byte array if all
characters fit in Latin-1. Otherwise it uses an immutable array of UTF-16
code units. Lifting accepts either canonical array type, checks surrogate
pairs, and traps on null, mutable or unrelated arrays. For compatibility
with [wasmparser 0.264](https://github.com/bytecodealliance/wasm-tools/blob/v1.264.0/crates/wasmparser/src/validator/component_types.rs#L256-L289),
a concrete compact byte-array signature retains its Latin-1-only behavior.
Use an abstract array to allow either width.

The validator requires a concrete byte array even in compact mode.
If it reports that mismatch, the compiler independently validates each
original core module including all bodies, then validates component
bindings in a separate [type projection](../src/component/gc_compact.rs).
The projection gives abstract arrays a concrete type in a recursion group
of unused length. The adapter checks that this type only describes compact
strings. Core execution uses the original instructions and types. The
linker appends canonical array types, so the guest needs no explicit
declaration for either width.

[GC maps](../tests/guests/gc-maps.wat) use arrays of two-field structs.
Their Rust representation is a list of key/value products. The compiler
retains each source map declaration for key validation and redirects
uses to a list of tuples, following the draft desugaring. The
[combined fixture](../tests/guests/gc-map-compact.wat) imports an outer
map type through a nested component and passes narrow and wide strings
in a single entry. WIT extraction reserves an unused fixed-list length
in a temporary validation view. It restores maps before printing the
world, preserving ordinary lists and fixed lists of pairs even when
their elements share the same key and value types.

[GC-to-GC calls](../tests/guests/gc-reuse.wat) preserve source reference
identity for immutable arrays and records with matching core types,
including lists of variants and packed async results. A container of
variants can be reused only when every case and its payload are immutable.
Lifting floats into host values canonicalizes NaN bits, including in an
async task result, while preserving signed zero. The compiler propagates mutability through
the core type graph. An adapter copies mutable storage and converts handles
in the destination component's namespace. Nested immutable children can
still retain their references. Strings require matching encodings and
still undergo validation. Immutable numeric lists can cross without
constructing per-element host values. The fixture checks reference equality
for a 600,000-element u32 list. UTF-8, UTF-16 and compact string lifting
read a single checked slice. UTF-16 decoding writes directly to the output string. Calls through the host or linear memory
use ordinary component values.

[Shared GC objects](../tests/guests/gc-shared.wat) are allocated and
read under the same runtime lock as guest operations. A private struct
can reference a shared struct or array. Reads of nested shared fields
reuse the active lock. The shared heap has its own allocation limit and
does not run the private heap's automatic collector.

The [pipeline](../tests/guests/pipeline.wat) relays a stream and future
through a separate GC component using opaque external references. A null
end traps. The [reference guest](../tests/guests/gc-refs.wat) passes both
readable ends together in a GC struct, calls an async UTF-16 child from
a UTF-8 parent and checks that a cancelled import permits the next call.

[GC cases](../tests/guests/gc-cases.wat) support variants, options and
results in the [draft GC format](https://github.com/WebAssembly/component-model/pull/773).
A recursion group starts with the base struct and its immutable tag.
The tag uses i8 for up to 256 cases and i16 for up to 65,536 cases,
then i32. Each case is a final subtype with the same tag field and
an optional immutable payload. Lifting checks the tag against the actual
subtype before reading a payload, including in an async `task.return`.
A bare base or a mismatched tag traps. Matching immutable cases retain
their identity through nested GC calls. The compiler also accepts the
[earlier empty-base convention](https://github.com/WebAssembly/component-model/issues/525)
where the runtime obtains the index from the concrete subtype alone.

### Canonical memory32 and memory64

Each adapter uses the pointer width of its selected memory. A component
can use both widths, including opposite ends of a stream. The linker
tracks memory identity through core imports and aliases. A string or list
occupies two words in guest memory. Aggregate layout, indirect parameter
and result pointers, allocator calls and async result buffers follow the
same width. Compact Latin-1/UTF-16 uses the high bit of the length word to
mark UTF-16. Resource and waitable handles remain 32-bit.

The [mixed-width guest](../tests/guests/canonical64.wat) passes nested lists
and options, a 17-field indirect tuple and a delayed host string through a
64-bit memory. It sends two strings to a nested 32-bit reader, one element
per read, so each cursor must advance by its own element size. The
[driver](../tests/fixtures/canonical64.in) checks that addresses and lengths
above 4 GiB cannot alias low memory. These negative cases use small memories.
The configured page limit and host address space still bound allocations.

## Initialization

The generated constructor runs core and component starts in instantiation
order. A start can call a lifted function or a host import. Synchronous host
starts call `Host::canonical`. Async host starts use `canonical_start` and
poll pending tokens to completion. Each host start and poll consumes fuel,
and runtime cancellation or a deadline can interrupt construction. Host
implementations own any pending external work after a runtime interruption.
Nested components can use an earlier start result as a typed value argument.
The generated `take_component_value(name)` method moves an exported result
out of the instance once. Unknown and already-consumed names return
`Trap::UnknownExport`. A trap in any initializer aborts construction. Host
side effects before that trap are visible.

Root value imports call `Host::component_value(name)` once at construction.
Each call consumes one unit of fuel. The runtime checks cancellation and
deadlines before the callback and before accepting its value.
Nested host members use `#` between segments. For the versioned group in the
root value fixture, the host receives `settings#example:catalog/group@1.2.3#inner`.
An alias preserves the original slot and host import path when another
interface exports the value under a new name.
The runtime checks the complete shape and integer range of each value and
host start result, even if no core function consumes it. The default host
reports a missing import. [Root value tests](../tests/fixtures/root-values.in)
check nested lists, integer ranges, value visibility after interface narrowing
and one-time export ownership.

A module instantiated after a start initializes its active table and
memory segments at that point. The linker turns them into passive
segments, emits a private initializer and drops each segment after use.
Imported state can therefore be shared across a start. The
[start fixture](../tests/guests/start.wat) checks ordering across instances,
value movement and failure during startup.

## Nested components

### Static linking and isolation

The compiler validates the entire graph, including unused definitions. It
resolves lexical aliases and instantiation arguments before emitting Rust.
Instantiating a definition twice creates two sets of local memories,
globals, handles, tasks and waitable sets. An explicitly imported core
object keeps the identity of the original object.

[Outer core type aliases](../tests/guests/gc-outer.wat) can name a GC
builtin signature directly or supply a field or parameter type to a new
signature. Validation preserves whole recursion groups and their member
indices when following aliases across multiple nested components.

| Boundary | Supported bindings |
|---|---|
| Root imports | Functions, interface instances, values and types |
| Nested instantiation arguments | Functions, instances, types, core modules, component definitions and values produced by earlier starts |
| Outer aliases | Core modules, component definitions and types |
| Instance members | Functions, types and values |
| Public invocation | Lifted functions by name or `interface#function`, exported values via `take_component_value` |

Aliases use the declared name of each interface. Host calls and public
lookups include its version suffix. For example, the [re-export
guest](../tests/guests/reexport.wat) aliases `example:registry/store/reader@1`
and exposes `catalog#example:registry/store/reader@1.2.3#later`.

An instance re-export exposes the members of its declared interface. A
child can accept a narrower interface than the supplied instance, or an
export can declare a narrower type. Re-exported members retain their original
bindings. Members outside the declared interface are unavailable at the
new path.

A core module or component definition can be passed to a nested
instantiation. It cannot be exported as a runtime object. [Re-exported functions](../tests/guests/reexport.wat)
forward calls to the original host name, including members of a renamed
interface. Forwarding checks both input and result values. Async exports
drive the host token and propagate cancellation on each poll. No linear
memory is needed on this path.

The [nested guest](../tests/guests/nested.wat) instantiates one worker twice.
Its client imports an interface and two functions, then lowers those functions
to core imports. The bridge copies values across the memory boundary. A
UTF-8 caller can use a UTF-16 callee with a separate allocator and
post-return hook. Supported arguments and results include scalars, strings,
error contexts, owned resources, readable streams and futures, and aggregates
of these types. Borrowed arguments are scoped to their call. A channel
payload cannot contain a borrow.

### Dispatch and suspension

A synchronous lower runs the child to completion. An async lower can return
a completed result immediately or a pending subtask. The following cases
are exercised by the [deferred guest](../tests/guests/deferred.wat) and
its [host driver](../tests/fixtures/deferred.in).

| Child behavior | Caller behavior |
|---|---|
| Stackful yield | Resume the saved instruction and register stack on a later poll. The implicit thread keeps its index across both yields. |
| Wait for a pending host import | Poll the host token until an event is available, then deliver the event into child memory. |
| Synchronous future read | Return control to the parent so it can write the value and resume the reader. |
| Callback yield | Invoke the callback on a later poll, including delivery of a requested cancellation. |
| Trap after suspension | Propagate the trap, release stack reservations and allow a subsequent call. |

A caller can start a child in one export and poll or wait in another.
A poll advances the child. A blocking wait drives pending work until it
observes an event or a trap. The caller must keep its result buffer valid
through delivery. Parked registers count against the stack budget and
suspended GC references remain pinned. The runtime keeps the origin of a
subtask so a stale token cannot resume a different child.

An instance executes one task at a time. It can retain multiple suspended
tasks, each selected by a distinct bridge token. Borrowed handles leave the
visible table during suspension and return only when their task resumes.
The [driver](../tests/fixtures/deferred.in) starts 32 calls into one
instance, collects garbage and finishes in reverse order. It checks every
destination and the restored stack and handle limits. Reentering an
actively executing task still traps. A stackful child schedules runnable siblings before
deferring to the parent. A worker can yield across parent calls while
its implicit thread is parked. The deferred guest checks this from
inside two nested core continuations. If all runnable siblings block, the
group returns to the parent. Each poll checks the waiters, allowing a later
wait on a memory-backed set to finish before an earlier GC set. The stackful
bridge parks the entire core continuation chain on a deferred wait. Callback waits are handled at the
callback boundary. Backpressure queues nested asynchronous lowerings in STARTING.
The caller retains indirect argument storage until the next progress event.
A poll after release can report STARTED or immediate completion. Cancellation
before acceptance returns status 3 without lifting arguments. The [GC
queue test](../tests/guests/gc-queued.wat) collects while an array argument
is reachable only through the queue. There is no background executor advancing nested tasks between polls.

The compiler caps expansion at 4,096 component instances, 24 levels and
512 MiB of cumulative input and lexical environment charges. An instance
graph also has an aggregate type description budget. Runtime adapters
share the stack, fuel, handle and diagnostic limits across the graph.
The depth limit of eight nested calls includes guest-to-guest calls,
allocators and destructors.

## Resource lifetime

Each generated instance owns a lazy table of up to 65,536 live handles.
A guest handle tracks its resource type, representation and ownership.
Aliases of the same resource type share its identity. Distinct resource
types remain distinct even when their representations are equal. Cancelling
a call that borrows one resource leaves another resource with the same
representation available to its owner. An aggregate transfer validates every
handle before consuming an owner. Duplicate moves, wrong types and stale guest
handles trap. A borrowed handle must be released before the export returns.
Handles from failed argument lowering are discarded. Leaked borrowed handles
are revoked on return or trap. For a borrow of a locally defined type the
guest receives the representation directly.

The [GC handle guest](../tests/guests/gc-handles.wat) uses the draft
`0x48` option prefix for `resource.new`, `resource.rep`, `resource.drop`
and `error-context.drop`. The WAT form appends `gc` after the resource
type or drop operation. The corresponding handles are non-null external
references. Type checks reject construction of imported resources.
Runtime checks reject forged tags, wrong resource identities and repeated
drops. GC error creation and debug-message retrieval also accept explicit
core signatures with a non-null external reference.

[64-bit resources](../tests/guests/resource64.wat) use
`ComponentValue::Handle64(u64)` at the Rust boundary. Guest handle
indices remain 32-bit. The underlying representation keeps all 64 bits
through creation, ownership transfer, local borrows, GC handle boxing,
representation queries and destructor calls. A handle with the wrong
width is rejected before entering the guest. Synchronous and async GC
lifts can take a borrowed local resource directly as its i32 or i64
representation. Imported resources still require an opaque external
reference. The direct external-reference dialect boxes a local borrow
in a temporary handle, which the guest must drop before returning.
The validator resolves representation and address widths in declaration
order, including constructors that follow a stackful GC lift.

[GC-backed resources](../tests/guests/gc-object.wat) use `(rep (ref any))`.
The defining component keeps a rooted reference and passes an opaque
`ComponentValue::Handle` token across component or host boundaries.
A GC lift can borrow the actual object directly. A linear lift cannot take
such a local borrow, even inside a tuple in an unused component. Task-local loans protect
it during suspension. Both i32 and external-reference handle conventions
can create an object, recover its representation or drop it. The compiler
checks that the destructor takes one non-null `(ref any)` argument. The
[driver](../tests/fixtures/gc-object.in) collects while the host holds the
token and verifies that dropping it in another component runs the original
destructor, invalidates stale tokens and releases the object.

Local i32 and i64 resources support `resource.new`, `resource.rep` and `resource.drop`.
Dropping an owner removes the entry before invoking the optional guest
destructor, even when that call traps. Nested calls reuse the original
instance and fuel budget. An explicitly bound resource type retains its defining
instance across nested imports and aliases. A receiver gets a fresh local
handle. A borrow passed to the defining component supplies its underlying
representation. Dropping a transferred owner invokes the destructor on the
original instance. The [ownership test](../tests/guests/ownership.wat)
binds two instances of one factory through direct and interface imports,
then checks cleanup, stale handles and destructor traps. For an imported
type the host receives a
`resource-drop` callback with the type ordinal as the function name and
the representation as its argument. Embedders are trusted to provide
valid representations and respect the lifetime of transferred owners.

A task must drop every imported borrow before calling `task.return` or
`task.cancel`. The [borrow scope guest](../tests/guests/borrow-scope.wat)
checks both orders and covers [standard and opt-in legacy cancellation delivery](component-async-audit.md#migrating-cancellation-delivery). Dropping a borrow after either resolution operation is too late,
even if the core function has not returned yet.

For numeric list and stream representations, see the
[GC transfer details](component-gc-details.md) and the
[paired benchmarks](component-gc-performance.md).

## Async component calls

Use `component_start(name, args)` for cooperative entry. A pending token
identifies a single call on that instance. Pass it to
`component_poll(token, cancel)` until it returns a result or acknowledges
cancellation. Multiple calls may be outstanding. A poll consumes a completed
token. Hosts keep their own token namespace, and forwarding preserves
the public token even when the host changes its internal token. Cancellation
remains requested over successive polls.

When the guest acknowledges a cancellation with `task.cancel`,
`component_poll` returns `Ok(ComponentCall::Cancelled)`. This applies to
requests made through the poll argument or `Host::canonical_cancel_requested`.
The completed token can no longer be polled. Blocking `invoke_component`
and worker-based `invoke_component_async` report acknowledged cancellation
as `Err(Trap::Cancelled)` in the invocation result.

An export can publish its result with `task.return` and then suspend.
The caller receives the result once. Call `component_drive()` to advance
each such continuation by one turn, including work in nested instances.
The return value counts continuations still awaiting progress. A pending
I/O operation may require external input before this count decreases.
No native worker runs implicitly. The [root tests](../tests/fixtures/async.in)
check 32 early returns and 64 outstanding callbacks. The
[nested tests](../tests/fixtures/deferred.in) check cleanup in a child.

The compiler validates the async encodings understood by wasmparser 0.264.
The generated runtime implements the synchronous, stackful async and callback
calling conventions in the [Canonical ABI](https://github.com/WebAssembly/component-model/blob/main/design/mvp/CanonicalABI.md).
A single mutable instance runs one guest turn at a time. Multiple top-level calls may be suspended. Use
`invoke_component` to drive the invocation on the current thread, or move
the instance to a worker with `invoke_component_async`. For example, with
the [async guest](../tests/guests/async.wat):

```rust
use igata_guest::{ComponentValue as V, Instance, Limits, Trap};

async fn example() -> Result<(), Trap> {
    let vm = Instance::new((), Limits::default())?;
    let pending = vm.invoke_component_async("pause", vec![V::Unsigned(37)])?;
    let (vm, answer) = pending.await.expect("component worker panicked");
    assert_eq!(answer?, Some(V::Unsigned(37)));
    let (_, second) = vm.invoke_component_async("pause", vec![V::Unsigned(4)])?
        .await.expect("component worker panicked");
    assert_eq!(second?, Some(V::Unsigned(4)));
    Ok(())
}
```

A worker requires a `Send + 'static` host. Its future supports `.wait()` for
callers without a Rust executor. Cancelling or dropping it requests a runtime
interrupt at a budget check. An explicit cancellation still lets the caller
recover the instance by awaiting the result. Each outstanding invocation
uses a worker thread. The embedder must bound concurrency and handle host
panics. Guest traps do not undo guest writes or host effects.

### Imports and scheduling

An async lower passes up to four flat arguments directly. Additional slots
require an argument record. A non-void result always uses a guest return
pointer. `Host::canonical_start` defaults to an immediate result from
`canonical`. A backend can return `ComponentCall::Pending(token)` and
implement `canonical_poll(token, cancel)` to make progress without blocking.
A poll may replace the token, resolve with `Ready`, or acknowledge a
cancellation with `Cancelled`. The [host fixture](../tests/fixtures/async.in)
shows deferred numeric and string results. A pending subtask keeps its
resource loans until completion or cancellation is delivered.

Callback exports can yield, wait on a set, and resume with a three-word
event. Stackful exports can call wait or poll directly. Context slots
survive callback reentry and start at zero on each invocation. A cooperative
`canonical_cancel_requested` notification lets the guest call `task.cancel`.
A successful async guest must call `task.return` exactly once. The runtime
copies its result there and finishes running the guest before exposing that
result to the embedder. It checks types and memory options at return.

Waitable sets use deterministic round-robin delivery. Polling consumes fuel.
A waiting guest can pass control to a ready cooperative thread. A wait
or synchronous channel operation with no possible producer traps. Blocking
host I/O and concurrent external entry into one component are unsupported.
Direct host entry under backpressure returns a resource limit error. Runtime
cancellation and deadlines remain independent of protocol cancellation.
Forwarded host calls check both before accepting a ready result, including
results returned directly by an async start or by a later poll. This
checkpoint consumes no additional fuel.
An interrupted poll of a forwarded host call retains a pending result's
latest host token and any protocol cancellation request. After clearing the
runtime interruption, retry with the same public token. An interrupted
terminal poll consumes the public token.
The host owns external work and any cleanup of outstanding tokens after
a hard interrupt. Snapshots cannot rewind an external service.

### Cooperative component threads

`thread.new-indirect` uses the selected table at the time of creation. The
compiler retains function bodies eligible for an i32 or i64 closure call.
A new thread starts suspended. Guests can enqueue it with
`thread.resume-later` or switch directly with the suspend-then-resume and
yield-then-resume operations. Promotion preferentially selects an already
ready thread. The scheduler otherwise uses a FIFO queue. Context slots
are private to each thread. Guest memory, globals and task results are
shared by the group.

Parked threads keep their own register stacks, return frames and GC roots.
They share the invocation's stack, call-depth and fuel limits. A trap
discards the parked stacks and releases the roots and stack reservations.
The [cooperative fixture](../tests/guests/cooperative.wat) covers 8,192
yields, context switches, wait-set delivery and synchronous future transfers,
table errors and recovery after a worker traps. It also exercises the
case where the implicit thread returns a callback action while an explicit
worker is still ready. After draining that worker, the scheduler restores
the implicit thread's context with its result. The callback sees its own
slot value even if the worker wrote a different value to the same slot.

At most 4,096 threads can belong to a single group. Guest threads run
cooperatively within one invocation on the same native thread. A task must
drain its group before returning control to its caller or a callback.
Both context slots use the same integer width, i32 or i64. Each thread owns its
active core continuation chain. Switching away retains the caller roots
and stack reservations. The cooperative and deferred guests exercise
8,192 yields, nested resumes, tail calls to yield, traps and recovery.
Threads can wake a suspended peer in another task of the same instance.
An explicit switch immediately runs the selected peer. The runtime saves the peer's result until its caller polls. A resume-later request queues a peer for a future turn. The
[cooperative fixture](../tests/fixtures/cooperative.in) alternates two
tasks for 2,048 rounds, checks 4,096 round trips without intervening host polls and pairs synchronous and asynchronous exports.
Use cooperative entry when the peer must run before the caller resumes.

### Shared component threads

Ordinary component calls report one available agent and decline parallel
spawns with a zero return value. To opt in, use
`vm.invoke_component_parallel(name, args, parallelism)`. The bound includes
the caller and limits all spawned descendants over this invocation to at
most 63 additional agents. Each receives a fraction of the remaining fuel.
Unused fuel is returned at join. The caller drains all descendants before
returning. The first worker trap interrupts the rest of the group,
including a parent blocked in an atomic wait.

The [async ABI audit](component-async-audit.md) covers task termination,
agent limits, loan lifetimes and verification. Each instance retains the
first reported parallelism across calls and workers.
An agent runs a shared i32 or i64 closure resolved by `thread.spawn-ref` or
`thread.spawn-indirect`. The host remains on the caller thread. Agents
share declared shared memories, tables, globals and heap entities. Private
runtime state is cloned, so provision memory for each permitted agent.
Use a deadline for guests whose synchronization can deadlock. The
[agent fixture](../tests/guests/agents.wat) checks shared atomic additions,
nested spawn limits, table errors, and interruption in either direction.
The opt-in applies to the selected component. A nested component still
uses the ordinary single-agent policy.

### Streams, futures and errors

A guest may create, read, write, cancel, forward and drop stream and future
ends. Numeric transfers copy bytes directly. Except for unit and numeric
elements, a rendezvous requires distinct component instances, even for
zero-length readiness probes or separate GC buffers. The runtime lifts a batch in the
writer's scope and lowers it in the reader's scope. The
[payload fixture](../tests/guests/payloads.wat) moves a tuple containing
a future and an error context between components and out to a host.
It also checks that a resource sent through a future to a nested
component gets a new handle when returned. The [pipeline](../tests/guests/pipeline.wat) moves
a pending UTF-8 stream to a UTF-16 consumer, uses the consuming component's
allocator, and delivers completion to the original writer. It also checks
a one-shot future and a readable end passed through both host and guest.
The runtime checks buffer alignment, length, bounds, direction, type, ownership
and one-shot future completion. Partial stream copies report element
progress. A waiting writer or reader receives an event when its peer makes
progress or closes. Readable handles can cross an export boundary and
return as a later argument to the same instance. The receiving side obtains
a new guest handle. A stale guest index cannot access a host-owned end.

[Forwarding a finite host input](../tests/guests/gc-forward.wat) transfers
the queue into the receiving component's namespace. If that component
already issued a read, forwarding fills its saved buffer and queues a
completion event. Remaining stream items are available to subsequent
reads. The completion count includes any prefix already transferred before
forwarding. A dropped stream takes priority over cancellation and retains
the count. A completed future also wins a race with cancellation. The
fixture checks these cases and a UTF-16 future across two instances and
intervening collections.

For a returned `V::Handle(id)`, call `vm.component_read(id, limit)` with a
positive limit. `Poll::Ready(Some(items))` supplies values,
`Poll::Ready(None)` signals closure and `Poll::Pending` means no write has
been issued. Drive the producing guest before polling again. Finish with
`vm.component_close(id)`. The host may also supply finite inputs as in the
table above. Error contexts use a bounded diagnostic store and the selected
string encoding. Handles share the per-instance count limit.

## Preview 2 capabilities

The optional `component::Preview2` host supplies explicit input buffers,
environment, CLI exit status, bounded stdout and stderr, stream resource
handles, timer polling, and optional clock and random providers.
No clock, random provider, files or mutable storage are granted by default.
An embedder can set `Preview2::insecure_seed` to an explicit pair of `u64`
values for [WASI 0.2 `insecure-seed`](https://github.com/WebAssembly/wasi-random/blob/v0.2.3/wit/insecure-seed.wit).
The guest receives only that non-cryptographic pair; no entropy source or
`wasi:random/random` capability is implied. With no pair, the import traps
with `UnknownImport`, even if a separate `random` provider is configured.
Unsupported callbacks fail with a trap.

With a monotonic clock, an asynchronous `wasi:io/poll` call can park until
a timer expires. Use `component_start` and `component_poll` for a cooperative
export. Each poll samples the clock once, preserving the order and duplicate
indices of ready inputs. Cancelling a pending call releases its saved handles.
A host can retain up to 65,536 poll input entries across pending requests.

For synchronous `poll` and `[method]pollable.block`, a host can provide
`Preview2.wait_until` alongside `Preview2.clock`. This function receives the
earliest absolute monotonic deadline in nanoseconds. It must bound its own
wait because the runtime cannot interrupt host code. Returning true requests
one readiness check. If no event is ready, the hook declines the wait, or
the hook is absent, the call returns `Trap::UnknownImport`. Cooperative
polling never calls this hook. The [timer driver](../tests/fixtures/preview-wait.in)
uses a virtual clock to exercise both modes without sleeping.

The host follows the [WASI 0.2.3 stream contract](https://github.com/WebAssembly/wasi-io/blob/v0.2.3/wit/streams.wit)
for output permits. Direct callers of `output-stream.write` and
`output-stream.write-zeroes` must obtain a fresh `check-write` allowance on
the same stream before each operation. An excessive or missing permit traps.
A sink that runs out of space after granting a permit returns `closed`.
Blocking write-and-flush wrappers accept at most 4,096 bytes per call.
Zero-filling a file updates existing bytes and zeroes sparse gaps. Splice
and blocking splice transfer up to the requested count and the current
write allowance, capped at 65,536 bytes. A full sink leaves the input cursor
unchanged. Overlapping file ranges observe the input before the write.
The [host driver](../tests/fixtures/component.in) exercises these rules
against buffered standard streams and copy-on-write scratch files.

`--mount NAME=FILE` snapshots one regular file up to 16 MiB as
`/guest/NAME`. `--scratch BYTES` allows a guest to create files up to an
aggregate byte limit in that virtual directory. Reads, writes, stat,
directory iteration, stream I/O, resize and unlink operate on private
buffers. Snapshots are immutable and files use copy-on-write across host
clones. A removed file remains accessible through already-open handles.
Names must be single path components. The directory holds at most 4,096
file slots and the host permits 65,536 live handles. Guest paths are never
passed to native filesystem operations. There is no networking, nested
filesystem, symbolic-link support, general asynchronous I/O or complete
Preview 2 conformance.

## Verification

```sh
cargo +ohm test --locked --features wit --test component -j1 -- --test-threads=1
bash scripts/wasip2.sh
```

With `wit` enabled, [the component suite](../tests/component.rs) runs 43
integration tests. It compiles the generated guests offline, including
projects split across three Cargo code shards.

| Tests | Coverage |
|---|---|
| 19 input and adapter tests | GC signature inference, scalar, reference, flat multi-value records, sum, map, array constructors, compact string, shared and async GC bindings, rejection of unsupported GC shapes, nested core extraction and feature validation, GC reference identity, WIT signatures, CLI invocation, memory32 and memory64, Unicode encodings, indirect arguments, invalid discriminators, bounds traps, post-return hooks and Preview 2 capabilities |
| 4 graph tests | Independent instances, recursive core type aliases, alias resolution, expansion limits, start ordering, linear values and initialization traps |
| 6 resource tests | GC reference and 64-bit resource representations, GC handle operations and malformed binary prefixes, async borrow expiry, owned and borrowed handles, duplicate transfers, destructor reentry, origin routing and cleanup after errors |
| 8 channel tests | Future bit validation, forwarding finite inputs to pending reads, GC arrays, result cells, buffer lifetimes, invalid options, cross-memory transcoding, nested future and error handles, ownership transfer and host reads |
| 9 async and threading tests | Memory-free waits and polls, packed GC results and argument structs, callback and stackful reference results, host and child polling, cancellation, callback context restoration, cooperative stack switching, bounded native agents, trap recovery and 1,024 seeded invalid-handle trials |

The smoke script uses a Rust compiler with the `wasm32-wasip2` target installed.
It builds [a Rust command](../tests/guests/preview2.rs) with its toolchain's
normal component linker. The test checks arguments, environment isolation,
standard streams, immutable mounts and private file creation, readback and
deletion. To use another prebuilt copy of that same command set
`IGATA_WASIP2_INPUT`. Set `IGATA_BIN` to an Igata compiler built with
component support. The CLI compiles the generated project offline.

See [static component linking](component-linking.md) for binding module and component imports.

Execution traps now lock the store by default. See [store lockdown and migration](component-async-audit.md#store-lockdown).
