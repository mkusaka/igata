# Reusable independent unary vector relation projection

A generic source-only `UnaryRelationFrame<S>` accepts a 16-byte vector operand and caller-specified supported/allowed mathematical relations. Admitted proposed result replaces exactly the top vector, preserves prefix/locals/arbitrary Store S, and advances pc. Invalid shape, outside proven domain and rejected output are distinct, and distinct allowed outputs give distinct successor states. Specific value relations must be independently supplied and proved before claiming instruction coverage. No actual native frame, mixed scalar input, emitted code, runtime choices/traps/fuel or compiler correctness proof.

Pinned Verus 5/0 positive, 5/8 strict exactly intended false contracts, no warnings or other errors.
