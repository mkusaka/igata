# Embedding a compiled guest in C and C++

Use `igata capi` to publish a Rust guest, a separate static library adapter
and matching C11 and C++17 headers together. The generated build needs
only the Rust standard library. The [C test](../tests/fixtures/c_api.c)
and [C++ test](../tests/fixtures/c_api.cpp) link the same archive. Reproduce
on Linux GNU with mold from the repository root:

```sh
work=$(mktemp -d)
cargo +ohm run --locked --offline -j1 --bin igata -- capi tests/guests/c_api.wat -o "$work/guest"
api="$work/guest/capi"
cargo +ohm build --release --offline -j1 --manifest-path "$api/Cargo.toml"
lib="$api/target/release/libigata_c_api.a"
cc -std=c11 -fuse-ld=mold -I "$api" tests/fixtures/c_api.c "$lib" -ldl -lpthread -lm -o "$work/check-c"
c++ -std=c++17 -fuse-ld=mold -I "$api" tests/fixtures/c_api.cpp "$lib" -ldl -lpthread -lm -o "$work/check-cpp"
"$work/check-c" && "$work/check-cpp"
```

The same generation operation is available as
`igata::c_api::generate(input_path, output_directory)`. The compiler checks
signatures and stages the adapter in the same publication as the guest.
Use a dedicated output directory and regenerate through `capi` whenever the
input changes. Link only one such archive per executable. The C header
contains the corresponding export table in declaration order.

## C++ usage

```cpp
#include "igata.hpp"
#include <cassert>

int main() {
    igata::instance vm;
    auto values = vm.call("add", {igata_i32(20), igata_i32(22)});
    assert(values.at(0).of.i32 == 42);
}
```

The instance owns its guest state. Construction takes an optional
cumulative fuel limit, defaulting to 100,000,000. A missing name raises
`std::invalid_argument`. A guest trap raises `std::runtime_error`.
Use `vm.get()` for direct access to the C functions.

## Using wasm.h

The generated `wasm.h` exposes the same static library as `igata.h`. The
[complete C example](../tests/fixtures/c_api_module.c) uses an engine,
a store, the guest binary, two typed callbacks and a start-to-finish
instance lifecycle. The engine takes ownership of an optional configuration
and each store starts with its own copy of the execution limits.

This is ahead-of-time loading. `wasm_module_validate` and
`wasm_module_new` compare the core module header and each non-custom
section byte for byte against the compiled input. They skip custom
sections, including debug names and source maps, after checking each
section boundary, encoded name length and UTF-8 name. The archive contains
the matching core binary without custom sections in `capi/module.wasm`.
To use that module directly, call `igata_module_new(store)`.
`wasm_module_serialize` emits the stripped binary. Deserialization uses
the same match check. Sharing and obtaining a module produce separate
store handles to the same compiled code. Compiling arbitrary new Wasm
input at runtime is outside this adapter.

Inspect the module before instantiation with `wasm_module_imports` and
`wasm_module_exports`. Both return owned vectors in declaration order.
Names are byte vectors and may contain embedded zeros. Treat names and
types obtained from descriptors as borrowed until the vector is deleted.
A descriptor copy owns independent storage, including nested tag signatures.
Use `wasm_extern_type` to get an owned descriptor for a live external.

Use `wasm_func_new` or `wasm_func_new_with_env` to create a callback.
`wasm_instance_new` checks every supplied host function against the
corresponding import, including its store and complete signature, before
running initialization. Callers can delete their original functions and
type descriptors after instantiation. The instance retains copies and
the environment finalizer runs when the last copy is deleted. Serialize
ownership changes to native handles and release all store-local objects
before deleting their store.

A same-store instance can also import a matching function exported by
another instance of the compiled module. The importer retains the
provider. Re-exporting that function or returning it through `ref.func`
preserves its identity. Nested traps include both sets of Wasm frames.
See the [linking example](../tests/fixtures/c_api_link.c).

The standard `wasm_instance_new` path supports `wasm_instance_copy` and
instance reference casts. Module and trap references also support
identity comparison, store metadata and owned copies through
`wasm_ref_copy`. The generic copy retains the module or the trap’s
message, payload and frames. Exported guest functions, resources and
guest-owned reference handles keep the instance callable until the last
copy is released. Imported host resources retain their own underlying
storage. Copies of an instance refer to the same mutable guest. Release
all owned handles, including copied references and trap payloads, before
deleting the store.

## Trap frames

For an exported call, `wasm_trap_origin` returns an owned copy of the
innermost available Wasm frame. `wasm_trap_trace` copies all captured
frames in caller order, starting at the trap. Delete them with
`wasm_frame_delete` and `wasm_frame_vec_delete` respectively. Each frame
retains its instance. `wasm_frame_instance` borrows it from the frame.

Function indices and byte offsets refer to the original compiled input,
including custom sections for module offsets. Function offsets start at
the local declaration vector. Callers point to the call instruction.
Tail calls replace the current frame. Native callbacks, dynamic bodies
and suspended stacks have no static positions. Argument errors and
instantiation failures have no active exported call. Fuel exhaustion
identifies the entry of the charged block.
The [trace test](../tests/fixtures/c_api_trace.c) checks the instruction
bytes, deduplicated bodies, tail calls, exception unwinding and ownership.

## Imported tags

The Igata extension `igata_tag_new(store, type)` creates a fresh tag.
Pass it as an external in the import vector or as the environment of
a null callback in the low-level API. A tag import matches the full
parameter and result signature. The identity comes from the supplied
handle. Two slots can share a tag even when their names differ, and
two identically named imports can receive different tags. This applies
to catch clauses, re-exported tags and stack-switching handlers.

To throw a guest exception from a callback, return `igata_throw(tag)`
for an empty tag or `igata_throw_values(tag, &args)` for a payload.
The latter validates and copies the argument vector. The instance must
import or define the supplied tag. An exported definition can be passed
to a second instance in the same store. A callback may also throw that
tag back into the defining instance. The same tag index in two instances
has distinct identity. A guest catch can inspect the payload normally.
When an exported function lets an exception escape with an imported
or exported tag, use `igata_exception_matches(trap, tag)` to verify its
identity. `igata_exception_payload(trap)` returns a borrowed vector.
A trap copy owns its own vector and references. Unexported private tags
and instantiation failures report the trap code without that payload.
A linked guest can catch an exception raised by a provider with the
same imported tag. A different tag with the same signature reaches
only a catch-all. When the exception escapes the consumer during
the same invocation, the caller receives the provider's payload and
the combined trace. A newly raised exception retains its own payload.
The [C example](../tests/fixtures/c_api_tags.c) tests both directions,
including v128, externref, aliased tags and copied trap ownership.

## Imported tables

Pass a table from `wasm_table_new` as an external, or as the environment
of a null callback in the low-level API. The type must match the imported
private nullable funcref or externref element kind, table address width
and limits. Initial entries are usually null. The instance applies active
element segments directly to the host table. The table, its aliases and
any re-exports observe the same mutations, including bulk operations,
growth and host writes during callbacks. Each imported index counts
toward the aggregate table limit.

Host tables can be imported by several live instances of the same store.
Every active element segment writes into the shared backing, so a later
instantiation can replace earlier entries. The store retains first-class
guest functions, including their defining instances and live quotas, until
store deletion. Clearing a table releases its slots for reuse. A table
from a different store cannot be bound or receive a reference from this
store.
The [C test](../tests/fixtures/c_api_tables.c) exercises
indirect calls, quota checks, callback writes, overlap and copies to and
from an unexported guest table.

A guest-defined private table exported by a live instance in the same
store can supply multiple other instances. Each alias counts toward its
instance's table limit. Growth checks all live quotas in a stable lock
order before changing any entry. On the first link, function references
receive store tokens. Within the defining instance, reads recover the
original local function IDs. Other instances call the retained provider,
including for a runtime-defined function. The first publication of a new
function into a linked table requires the same serialization as other
callback registrations. Cross-instance externref entries support null,
store-owned foreign objects and opaque guest objects. Each guest object
token identifies its source instance and local object, including when two
instances allocate objects with the same local index.

The [linked table test](../tests/fixtures/c_api_table_links.c) exercises
active and passive elements, dynamic functions, overlapping copies,
bulk fills, mixed private and linked tables, object identity and growth.

## Imported memory

A `wasm_memory_new` handle owns a live host buffer. Pass it as an external
to `wasm_instance_new`, or as the environment of a null callback in the
low-level API. Use a type from `wasm_module_imports` to retain the declared
address width, sharing flag and page size. Types built from
`wasm_memorytype_new` use private 32-bit addressing and 64 KiB pages.
Memory import limits must be representable by the C API's 32-bit page
counts. The current page count must meet the declared minimum. A host
maximum may be lower than the declared maximum.

The adapter links the buffer before active segments and start. Repeated
imports share bytes and growth. Each memory index counts toward the
instance page limit, including duplicate aliases. Growth initiated by
the host or by any guest checks every live instance's budget before
changing the buffer. Re-exports retain an independent handle
to that buffer. Host callbacks can access imported memory using the
original handle. Reacquire pointers after growth or a guest call. Shared
memories support checked reads and writes and have no exposed raw pointer.
The [C test](../tests/fixtures/c_api_memories.c) covers mixed imports,
overlapping copies across aliases, callback writes, guest and host growth,
private wait traps and shared-memory access.

An instance can also import a matching memory defined and exported by
a live instance of the same archive in the same store. The consumer retains
the provider. Duplicate exports and re-exports preserve identity. The
provider's page budget remains in effect for as long as it is retained.
A borrowed pointer to private memory can be invalidated by growth through
*any* alias. Exclude concurrent guest calls and host access while using
the pointer. The [linked memory example](../tests/fixtures/c_api_memory_links.c)
uses two private aliases and a shared memory64, checks overlapping copies
and quota release, and rejects incompatible widths and limits.

## Imported globals

`wasm_global_new` creates a store-local mutable or immutable global with
an initial scalar, v128, null reference or foreign externref value. Pass it through `wasm_global_as_extern`
in the same declaration-order vector as imported functions.
`wasm_instance_new` checks the value kind, mutability and store before
running initializers. Repeated imports of a single handle share the same
storage across names and instances. A re-export of an imported global
retains that storage, including after the instance is released.

Each guest global.get and global.set observes the host cell directly.
This lets a callback read an earlier guest write and update the global
before the guest continues. Writes survive a subsequent trap.
The [C example](../tests/fixtures/c_api_globals.c) exercises start,
callback reentry through an imported global, aliases, mutations across
instances and both halves of a v128.

A matching global defined by a live instance of the
same archive can also satisfy an import in the same store. The provider
and consumer access the same cell, including during start, trap unwinding,
and calls through runtime-defined functions. The [linked global example](../tests/fixtures/c_api_global_links.c)
checks mutability, type and sharing mismatches, v128 lanes, and concurrent
updates by a dynamic function and a compiled one. Guest-defined reference
globals use the same store tokens as linked tables. The example exercises
function and object identity on both sides of the link.

Host-created funcref and externref globals can also be imported by
multiple live instances. The host may initialize a cell from a same-store
guest reference and replace it with references from other instances in
that store. A value read back by its original instance recovers its local
identity. Imports and writes using a different store fail. See the
[reference example](../tests/fixtures/c_api_ref_globals.c).
Use `igata_globaltype_is_shared` on a module import descriptor to
distinguish shared globals. Pass the descriptor to `wasm_global_new`.
Each read-modify-write operation holds the cell lock across the entire
update. The [threaded fixture](../tests/fixtures/c_api_shared_globals.c)
uses two live instances, aliased imports and a runtime-defined body.
A C import named `strings` uses ordinary positional binding, including
immutable externref globals.

## Imported functions

Bind one `igata_host_func_t` per import in declaration order using
`igata_instance_with_imports(limits, bindings, count, &trap)`. The generated
`igata_imports` table contains module and field byte lengths plus input and
result kinds. Duplicate module and field names remain independent. The
C++ constructor accepts a limits value and a vector of bindings.

Every function slot needs a callback before the start function runs.
For a global slot set the callback to null and set the environment
to a live host global created by `wasm_global_new`. The instance
copies the binding records, and the caller keeps each environment pointer
valid until all calls and the instance have finished. A callback writes
all its results, including their kinds, to the supplied vector and returns
null. Returning an owned trap transfers it to the adapter. A message from
`wasm_trap_new` survives guest startup and exported calls. Copy it with
`wasm_trap_message` before releasing the trap. Returning the
wrong vector size, buffer or result kinds causes `InvalidArguments`.
Never let exceptions cross the callback boundary.

A callback can call another available instance. Synchronous reentry into
its own instance returns `InvalidArguments` instead of waiting on the
execution lock. Cancellation remains available. Do not wait inside a
callback on a thread blocked by that same instance. Only the C adapter's
private guest rewrites imported function names to ordinal slots.
The [C](../tests/fixtures/c_api_imports.c) and
[C++](../tests/fixtures/c_api_imports.cpp) fixtures exercise these rules.

## Host objects

Create an opaque external reference with `wasm_foreign_new(store)`.
Host objects can travel through function calls and callbacks, tables,
globals, and any/extern conversions. A foreign object belongs to one
store. Every guest using the object sees the same opaque token, with no
host address exposed. Other stores reject that object.

Use `wasm_foreign_set_host_info_with_finalizer` to attach a host pointer
and a destructor. Copies and guest round trips retain access to the same
metadata. Replacing the pointer finalizes its previous value. The store
finalizes the remaining values on deletion, even when a guest held the
last reference. The host info operations also work on functions, tables,
memories, globals, tags and external handles created through a store.
Serialize metadata updates and destroy every dependent instance before
the store. See the [host object example](../tests/fixtures/c_api_foreign.c).

## Reference ownership

Nullable funcref and externref values travel as handles in `wasm_val_t.of.ref`.
A null pointer represents a null reference. Use `igata_ref_value(WASM_FUNCREF, ref)`
for function references and `WASM_REF_VAL(ref)` for external references.
The incoming reference is borrowed for a function call or a global write.
Callbacks receive borrowed arguments and transfer ownership of their results.
Use `wasm_val_copy` when returning an input reference from a callback. Each
instance has its own identity before start runs. A guest's external
object references travel through other instances as opaque store tokens.
Returning a reference to the source instance restores the original handle.
The adapter never passes a host address to guest code.

On 64-bit hosts, a same-store native or guest function can also enter the guest
as a funcref without a corresponding import. It can be called when its
signature matches an ordinary final non-shared function type in the
module. Other signatures can round trip through untyped funcref slots. The first
conversion retains the callback at store scope, so deleting a function
handle leaves table and global entries callable. Store deletion
releases these callbacks and their retained instances. The [linked guest test](../tests/fixtures/c_api_link.c)
checks calls through an unrelated guest's table after dropping the original
provider handle. Serialize first registrations and store
destruction. The [callback example](../tests/fixtures/c_api_callbacks.c)
covers same-signature callbacks, indirect calls, typed tail calls,
vector arguments and results, and mismatched signatures.

A returned `func.new` reference with a representable signature can be
cast with `wasm_ref_as_func`, inspected with `wasm_func_type` and called
directly. Its handle retains the defining instance. The
[shared-global fixture](../tests/fixtures/c_api_shared_globals.c) mutates
the source bytes and releases both instances before invoking the saved
body to check snapshot and environment identity.

Call `wasm_val_delete` on owned results from guest calls, C++ `instance::call`
and global reads. It releases a reference handle and does nothing for a
numeric or vector value. `wasm_val_vec_new` transfers its elements into an
owned vector. `wasm_val_vec_copy` makes independent copies and
`wasm_val_vec_delete` releases the owned elements and buffer. Stack vectors
created using `WASM_ARRAY_VEC` borrow their buffer. See the
[C](../tests/fixtures/c_api_refs.c) and [C++](../tests/fixtures/c_api_refs.cpp)
examples.

## Execution controls

Start with `igata_limits_default()`. Adjust `fuel`, `max_pages`,
`max_table`, `max_call_depth`, `max_stack_values` or `timeout_ms` before
`igata_instance_with_limits(limits, &trap)`. A timeout in milliseconds
starts during construction. Zero expires immediately. `UINT64_MAX` disables
the deadline. `igata_set_timeout` starts a fresh interval. `igata_fuel`
reports the remaining budget and `igata_set_fuel` replaces it.

`igata_cancel` can interrupt an infinite guest loop from a second thread
without waiting for the instance mutex. Like Rust execution, interruption
is cooperative. Wait for the first call to finish before invoking
`igata_reset_cancel` to reuse the instance. Keep the instance alive while
either thread uses it. The [C++ driver](../tests/fixtures/c_api.cpp)
checks cancellation, recovery and concurrent calls to a single instance.

The C++ wrapper also accepts `igata_limits_t` and exposes `fuel`,
`set_fuel`, `set_timeout`, `cancel` and `reset_cancel`.

## Globals, tables, memories and tags

`wasm_instance_exports` preserves mixed export declaration order. Check
`wasm_extern_kind` before using a typed cast. A mismatched cast returns
null. Aliases retain identity, including globals exported under two
different names. The [resource tests](../tests/fixtures/c_api_resources.c)
exercise all five external kinds and the [C++ test](../tests/fixtures/c_api_resources.cpp)
checks instance isolation.

- `wasm_global_type` describes the value kind and mutability.
  `wasm_global_get` and `wasm_global_set` access live guest storage, including
  v128 and shared globals. `igata_global_get` and `igata_global_set` return
  an explicit error code. Writes to immutable globals and writes with the
  wrong value kind leave the original bits intact.
- A table can export nullable funcref or externref elements. Use
  `wasm_table_size`, `wasm_table_get`, `wasm_table_set` and `wasm_table_grow`.
  A null value represents a null reference. Non-null results of
  `wasm_table_get` are owned and need `wasm_ref_delete`. Each is tied to
  the originating instance. `wasm_ref_as_func` can call a private guest
  function when its signature fits the C ABI. Such a function remains
  absent from named lookup and the module's export vector.
- `wasm_memory_size` reports pages. `wasm_memory_data_size` reports bytes.
  `wasm_memory_grow` enforces the guest maximum and host quota. Use
  `igata_memory_read_at` and `igata_memory_write_at` with the actual memory
  handle for range-checked access, including secondary and shared memories.
  `wasm_memory_data` borrows a pointer only for nonempty private memories.
  The caller must exclude concurrent access, check bounds and stop using
  that pointer before the next operation on the instance. Growth can
  relocate the buffer and deleting the instance invalidates the pointer.
- `wasm_tag_type` owns its signature. Release it with
  `wasm_tagtype_delete`. Use `igata_exception_matches` to inspect an escaped tag.

## C ownership and errors

- `igata_instance_new(fuel, &trap)` runs guest initialization, including
  the start function. Free each successful instance with `wasm_instance_delete`.
- `igata_find(instance, name, byte_length)` returns an owned function handle
  or null. Pass the byte length explicitly, even for names with embedded
  zeros. Free an owned function with `wasm_func_delete`. Alternatively,
  `wasm_instance_exports` returns a vector of external handles. Functions
  obtained by `wasm_extern_as_func` borrow their entry from that vector.
  Call `wasm_extern_vec_delete` once for the entire vector.
- Inspect arities or use `wasm_func_type`. Parameter and result type vectors
  borrow from that descriptor until `wasm_functype_delete`.
- `wasm_func_call` consumes caller-provided argument and result buffers,
  both with the exact arity. It checks each input kind before entering
  the guest. On failure the result buffer stays unchanged. Free the returned
  trap with `wasm_trap_delete`. If `wasm_trap_message` is used, release the
  copied message with `wasm_byte_vec_delete`. Guest effects prior to a trap
  remain visible.
- `igata_memory_size` reports the primary memory length in bytes.
  `igata_memory_read` and `igata_memory_write` operate on one through eight
  bytes in little-endian order and validate the entire range. Check
  `status.error` before reading `status.value`. These host functions can
  access primary linear memory even if the guest does not export it.
- Operations on one live handle are serialized. Separate instances can
  run concurrently. Finish all host use of a C allocation before freeing
  it. The low-level `igata_instance_*` constructors give the caller explicit
  lifetime control. Their guest function handles trap once the last instance
  handle is deleted. Instance IDs are monotonic and local to the linked library.

## Dispatch and allocation measurements

The generated adapter resolves a function handle to a prevalidated index.
Calls reuse the guest register buffers and return values through the
caller's packet. Packet capacity is the largest arity crossing this guest's
ABI, with one slot reserved for modules that only expose resources. The
allocation probe uses four slots and an 88-byte packet on a 64-bit host.
The former 64-slot layout required 1,048 bytes. Private functions
declared in element segments and
constant expressions stay reachable when the guest exposes funcref
values. Their signatures are stored once per canonical function type.

The [allocation probe](../tests/fixtures/c_api_alloc.c) wraps malloc,
calloc, realloc and posix_memalign at link time with mold. It runs one
warmup and then 4,096 calls to each of two functions. The Linux GNU
[baseline](https://github.com/mkusaka/igata/actions/runs/52750510565)
recorded 4,096 allocations for integer addition and 12,288 for a mixed
SIMD call. The [indexed path](https://github.com/mkusaka/igata/actions/runs/52750746288)
recorded zero for both. The test asserts both counts. This measurement
covers the warm scalar and vector fixtures in the debug archive.
The [callback probe](../tests/fixtures/c_api_imports_alloc.c) repeats the
same measurement across the host boundary. The
[prior callback path](https://github.com/mkusaka/igata/actions/runs/52751861154)
allocated 4,096 times for scalar calls and 12,288 times for mixed SIMD.
[Direct register access](https://github.com/mkusaka/igata/actions/runs/52752095976)
reduced both counts to zero. It reads arguments and writes results using
the existing register slices. Ordinary Rust host imports also copy vector
results directly out of their returned values.

The register path selects callbacks through a generated array of import
slots indexed by Wasm function ID. This removes decimal parsing on each
callback. The [paired release probe](../tests/fixtures/c_api_dispatch.c)
times one million calls per sample after 50,000 warmup calls.
An [Instabox run](https://github.com/mkusaka/igata/actions/runs/52761235419)
compared nine alternating samples per variant using process CPU time.
The medians for slots 0 and 127 were 29.631 and 29.830 ns with decimal
parsing, and 29.166 and 29.270 ns with indexed dispatch. The ranges
overlap. The test checks computed values and reports timings without
enforcing a speed threshold. Run `cargo test --test c_api callback_slot_dispatch_cost -- --ignored --nocapture`
on a GNU Linux host with mold to repeat the comparison.

Handle creation, traps, reference results, growing register buffers
and guest resource allocation can still allocate.

## Scope

This interface implements a source-level subset of the
[WebAssembly C API](https://github.com/WebAssembly/wasm-c-api). Include
`wasm.h`, `igata.h` or `igata.hpp` by itself.
The [C and C++ name check](../tests/fixtures/c_api_surface.h) covers
the public function names in [the upstream header](https://github.com/WebAssembly/wasm-c-api/blob/9d6b93764ac96cdd9db51081c363e09d2d488b4d/include/wasm.h).
This checks name resolution only. It provides no binary compatibility
guarantee with other engines. The `wasm.h` wrapper also defines `own`,
`float32_t`, `float64_t` and `MEMORY_PAGE_SIZE`. The archive embeds one precompiled module.
Runtime compilation and typed GC references are outside this adapter. Each exported signature may contain up to 64 parameters and 64
results of types i32, i64, f32, f64, v128, funcref or externref. The Igata extension
`igata_v128(lo, hi)` represents a vector as two 64-bit bit patterns in
low-to-high lane order. Mixed vector and scalar results retain their
declaration order. Internal guest code may use other
supported features. Low-level calls exchange fixed-layout integer packets
by value. Rust never dereferences a host data pointer. The adapter's
Rust 2024 `unsafe(no_mangle)` annotations reserve the ABI symbol names.
There are no unsafe blocks in the adapter, compiler or default guest.
