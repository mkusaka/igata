# Independent rotation bit-origin algebra (source-only)

These are inactive Verus proof drafts. The `.rs.in` files are not registered
with the verifier or ordinary Cargo. No compilation, verifier execution, or
accepted proof result is attached.

The [existing Wasm source semantics](https://github.com/mkusaka/igata/blob/ba26b565d9be6dfc1de113f07a80e7559a96de959eb72897c72ab5c09db62160/verification/wasm_semantics.rs)
already define i32/i64 rotate left and right, prove count masking, and
include concrete shift/rotation examples. Actual rotation coverage also
exists in separate evidence. These drafts do not claim new opcode coverage
or repeat that acceptance. Their distinct mathematical scope is every
valid destination bit's origin in the LSB-indexed cyclic bit sequence,
inverse and composition of origin indices, and per-bit inverse/composition
of the two directions for arbitrary masked counts at both widths. Boundary
witnesses include high count aliases and the 64-bit half-width rotate.

There are 13 named positive proof functions and five intended false
postconditions: wrong left and right origin directions, omitting a count
from composition, same-direction inversion, and using a 32-bit count mask
for a 64-bit word. Mathematical consistency of the concrete witnesses was
reviewed; actual syntax, solver counts and deliberate rejections remain
unobserved. No proof coverage is credited.

This is a standalone source arithmetic relation. It does not establish
actual generated Rust, machine-word extensionality, the optimizer or
selector, native state, validation, or fuel. A separate reviewed isolated
verification procedure is necessary before these drafts can count as proof.
