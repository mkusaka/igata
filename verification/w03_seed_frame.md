# W03: abstract seed result byte frame

This independent Verus specification covers **only** the 16-byte memory32 result representation of a pair of unsigned 64-bit values, in order. The motivating [component fixture](../tests/guests/preview2-seed.wat) imports `wasi:random/insecure-seed@0.2.3`. Its [actual native generated-code regression](../docs/verification-evidence/w03-seed-hosted-observation.json) checked five configurations and 50 assertions. That is a separate kind of evidence.

## Model and result

[`w03_seed_frame.rs`](w03_seed_frame.rs) represents memory as a sequence of bytes, with mathematical address arithmetic. The precondition admits a memory of at most 2^32 bytes, a nonnegative eight-byte-aligned address, and a full in-bounds 16-byte window. The two u64 values are otherwise unrestricted. The write specification splices the two explicitly encoded little-endian words into that window; a separately defined shift/OR decoder reads them back. The proof establishes:

- The first and second eight-byte slices are precisely the little-endian encodings in the supplied order, and reading at the two offsets returns the two original words.
- The memory length is unchanged. **Every** old byte outside the exact result region is preserved, not just the two guard bytes observed in the ordinary fixture.

The [strict negative source](w03_seed_frame_negative.rs) uses valid concrete inputs and three deliberately false postconditions: swapping the words, claiming growth, and claiming the following guard byte is overwritten. All three failed on their own designated postcondition, not a parser error or timeout. See the [machine-readable receipt](w03_seed_frame_evidence.json) for tool/source identities, exact outputs and resource scope.

## Reproduction and limits

Use the repository's pinned Verus 0.2026.12.27.fb52791 toolchain. In the `verification` directory, run:

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_seed_frame.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_seed_frame_negative.rs
```

Expect **4 verified, 0 errors**, exit 0 for the positive. The negative must report **4 verified, 3 errors**, exit 1, exclusively the three intended postcondition failures. Counts include solver obligations; the four passing items in the negative run are not additional coverage.

No ordinary Cargo target imports this proof. It neither proves the actual host capability/default-denial logic, Canonical ABI implementation or generated Rust equivalent to this splice, nor models a trap, fuel, global, allocator, entropy property, concurrency, memory64 or another component. Neither a compiler-wide lowering theorem nor downstream proof-code emission follows from this result.
