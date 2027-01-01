# Worker reply: Loom model source (unverified)

This isolated test crate models one worker completion and one future polling the
same reply. It is not part of the ordinary Cargo build. There is no new proof
or test result attached to this source.

`build.rs` checks unique fragments in [the worker template](../../src/worker.in)
and copies its response alias, lock helper, complete method, and poll method
into the test binary's build directory. The positive model retains those
operations and their order. Its mutex, condition variable and shared ownership
are Loom primitives; its wakers and contexts are test doubles. The response
is a non-`Copy` `Result<Vec<u64>, Trap>` with a model trap type.

The four positive cases cover completion first, registration first, replacement
of a registered waker, and a race between completion and polling. Three
deliberately wrong variants omit the wake, return a different response, or
retain the stale waker. Each negative case must fail independently at its
intended assertion. An unrelated panic, timeout, or partial run is not
evidence. Do not add these model cases to verified coverage until the exact
source has a complete run with a validated receipt.

The model does not cover real `Waker` callbacks, the native executor,
synchronous waits, cancellation, dropping the future, or Wasm-to-generated-Rust
equivalence. It does not replace either the existing [registered atomic waiter
Loom tests](../loom/) or the [worker-state projection](../tla/worker_reply.md).
