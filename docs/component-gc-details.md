# Canonical GC types and transfers

## Choosing a core signature

Igata supports both the explicit `core-type` dialect and the inferred
[GC ABI draft](https://github.com/WebAssembly/component-model/pull/773).
A declared signature must describe the actual core function. The compiler
checks its argument and result shapes separately from component linking.

* A record or tuple can flatten recursively into core values. A reference
  to one object still occupies a single slot. For draft signatures, the
  limit is 16 flat arguments on lifts and synchronous lowers, four on
  asynchronous lowers, and 16 synchronous results.
* When the argument vector exceeds its limit, the caller passes an
  immutable struct containing the original parameters. A large result
  uses its own storage type. The compiler stops constructing a flat
  field plan as soon as the result cannot fit.
* A packed async lower receives a mutable result cell after the
  arguments when a result exists. Its reference-typed field must be
  nullable. The cell can be traced by the scheduler while the caller waits.
* A final argument struct, result cell or map entry accepts a concrete or
  exact reference to that type. A variant needs a non-exact base reference
  because its actual objects inhabit case subtypes. The runtime checks that
  the packed discriminant agrees with the case subtype before reading the
  payload.

The [spill guest](../tests/guests/gc-spill.wat) exercises exact references to
both the argument struct and the result cell. The [map guest](../tests/guests/gc-maps.wat)
uses exact references to entries that themselves contain nested arrays.
The [case tests](../tests/component.rs) reject exact variant bases, mutable
discriminants, wrong widths and mutable payloads.

## Which objects survive an adapter call?

For GC-to-GC calls, the compiler computes whether the entire object graph
can be treated as immutable. A compatible object with no handles keeps
its identity across the boundary. When its type contains a string, the
encoding must also agree. Reusing an object never bypasses validation of
UTF-8, UTF-16, flags, booleans or variant payloads. Every bit pattern is
valid for an integer array, so that path can defer decoding until a copy
is actually needed.

A tuple containing a readable stream must be rebuilt because a stream
index belongs to one component. Each parent container also needs a new
object. An independent immutable byte array inside the tuple can still be
shared. The [identity guest](../tests/guests/gc-reuse.wat) moves a
`list<tuple<list<u8>, stream<u8>>>` through a child, uses `ref.eq` on all
three levels, and drops the returned readable handle and original writer.

## Streams and polling

| Transfer | Copy strategy |
| --- | --- |
| GC array to GC array, numeric | Checked heap copy with no host value per element |
| GC array to linear memory, either direction, numeric | Chunks of at most 128 values, with little-endian encoding and element offsets |
| Finite host queue to guest, numeric | Borrow the queue, write to the checked destination and drain only after success |
| Guest to host, numeric | Decode a checked slice in one batch and skip resource traversal |
| Handle-bearing payload | Validate the whole batch in the source scope, transfer handles and lower under the destination scope |

The [mixed-stream guest](../tests/guests/gc-mixed-stream.wat) and its
[driver](../tests/fixtures/gc-mixed-stream.in) check chunk boundaries, source
and destination offsets, short reads, end-of-stream and both transfer
directions. The largest round trip uses 250,000 unsigned 64-bit values.

A zero-length write probes readiness. A host read with positive capacity
acknowledges the probe and returns `Poll::Pending`. Closing the reader
then notifies the writer. The [channel driver](../tests/fixtures/gc-channel.in)
collects between polls to check that the pending operation remains valid.

Waitable-set polling keeps up to 16 matching IDs on the stack and spills
larger sets to a vector. The [wait guest](../tests/guests/gc-wait.wat)
exercises 1, 2, 15, 16, 17, 32 and 129 pending operations with a delayed
first completion to check cursor wraparound.

See the [paired benchmark report](component-gc-performance.md) for the
numeric list and string boundary measurements. It measures identity calls
separately from the stream correctness tests.

## Supplying live input from the host

Use `component_channel(export, parameter_index)` when the data may arrive
after a guest starts. The parameter index is zero-based. The generated
instance returns a readable handle for the guest and a writable handle that
stays with the host. Existing calls that supply a finite list or one future
value still work.

For example, the [live input guest](../tests/guests/live-input.wat)
has a `sum` export that reads up to three unsigned integers into linear
memory. The following sequence fills that pending read in two writes.

```rust
use igata_guest::{ComponentCall, ComponentValue as V, Instance, Limits};
use std::task::Poll;

let mut vm = Instance::new((), Limits::default()).unwrap();
let (reader, writer) = vm.component_channel("sum", 0).unwrap();
let ComponentCall::Pending(token) =
    vm.component_start("sum", &[V::Handle(reader)]).unwrap()
else {
    panic!("expected the guest to wait for input")
};
let send = |n| V::Unsigned(n);
assert_eq!(vm.component_write(writer, &[send(1)]), Ok(Poll::Ready(Some(1))));
assert_eq!(vm.component_write(writer, &[send(2), send(39)]), Ok(Poll::Ready(Some(2))));
assert!(matches!(
    vm.component_poll(token, false).unwrap(),
    ComponentCall::Ready(Some(V::Unsigned(42)))
));
vm.component_close(writer).unwrap();
```

A write never queues an unaccepted suffix. Keep that suffix and retry it
after driving the guest.

| Result | Host action |
| --- | --- |
| `Poll::Pending` | Keep all items. Drive the guest until a positive-capacity read is waiting. A zero-length readiness probe can also return this result. |
| `Poll::Ready(Some(n))` | Advance by exactly `n` items. The pending guest read may have more room before the guest takes its completion event. |
| `Poll::Ready(None)` | The reader has closed. Release the writer with `component_close`. |

Supply a nonempty slice for a stream. A future accepts a single value
once. While its reader exists, a future writer must deliver that value
before being closed. A stream writer can close with a pending read. The
completion then reports both the transferred element count and closure.
Passing a readable end into the guest moves ownership. Its old host ID
becomes invalid, while the writer remains usable across component scopes.

For nested channels, `component_channel_at(export, parameter_index, path)`
selects a type inside the parameter. Index a record, tuple or variant by
its zero-based field or case number. Step `0` enters the element type of
a list, stream or future. For `future<stream<u32>>`, create the future with
`component_channel("pipe", 0)` and the inner stream with
`component_channel_at("pipe", 0, &[0])`. Write the inner readable handle
to the outer future, poll the guest, then supply items to the inner writer.
The [driver](../tests/fixtures/live-input.in) exercises this sequence,
cross-component delivery, invalid writes, close events, and 32 concurrent
future reads using GC result cells with collections between deliveries.

The same driver races cancellation against a pending GC stream read. The
guest detaches the endpoint from the waitable set and checks the result of
`stream.cancel-read` before acknowledging `task.cancel`. With one item
copied, cancellation reports `18` (one item and status 2). With two items
copied before the writer closes, closure reports `33` (two items and
status 1), even if a cancellation event arrived first. A separate bulk
case delivers one live input through a 257-element GC read and then a
513-element linear read, retrying the suffix only after polling the guest.
