# Independent wide integer multiplication projection (source-only)

These are inactive Verus proof drafts. The `.rs.in` files are not registered
with the verifier or ordinary Cargo. No compilation, verifier execution,
or accepted proof result is attached.

The source-derived projection follows the
[`I64MulWideS | I64MulWideU` lowering arm](https://github.com/mkusaka/igata/blob/cda021df591c45fab87953a0a5ea3c62fc87b619497c24597c2c02f7c939d86b/src/lower.rs#L1112-L1122).
It relates an independent mathematical unsigned product or signed
two's-complement interpretation to widening the operands, multiplying, and
extracting the low and high bits by radix 2^64. The reference product bounds
justify representability and include signed minimum and maximum witnesses.
The admitted two-slot window retains its logical depth and its surrounding
slots. The actual stack layout is outside this projection.

There are 18 named positive proof functions and four intended false
postconditions: signed zero extension, unsigned sign extension, multiplication
narrowed before widening, and reversed result limbs. The concrete witness
identities were reviewed mathematically; actual solver counts, syntax
acceptance and the four intended rejections are unobserved. No proof
coverage is credited.

This is distinct from wide addition/subtraction. It does not prove
actual generated Rust, Wasm validation, native state, the whole compiler,
or fuel. A separate isolated verification procedure is necessary before
the drafts can count as proof.
