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
