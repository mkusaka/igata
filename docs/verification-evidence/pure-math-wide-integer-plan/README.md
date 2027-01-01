# Independent wide integer add/sub projection (source-only)

These are inactive Verus proof drafts, not accepted proof evidence. The
`.rs.in` files are not registered with the verifier or ordinary Cargo build.
No compilation, verifier execution, or proof result is attached to them.

The source-derived projection is tied to the
[`I64Add128 | I64Sub128` lowering arm](https://github.com/mkusaka/igata/blob/6dabd763c7ebce097fd9352755ac446e83395db66108cd0e4fc6b6014a99197a/src/lower.rs#L1100-L1110).
The independent mathematical reference uses carry and borrow with radix
2^64, comparing it to packing two 64-bit limbs into a 128-bit word,
wrapping addition/subtraction, and splitting the result. The model also
describes the admitted four-slot window, its two written slots, and
unchanged surrounding slots.

There are 11 named positive proof functions, including four bit-vector
assertions, and four intended false postconditions: omitted carry, omitted
borrow, reversed subtraction operands, and reversed result limbs. Verus
acceptance, the actual verified-obligation count, and all four deliberate
rejections remain unobserved. No proof coverage is credited.

The source-only model does not establish actual generated Rust, validation
of the stack depth or local layout, native state, full compiler correctness,
fuel, or runtime/performance behavior. A separate reviewed isolated
verification procedure is required before these drafts can be counted as
proof evidence.
