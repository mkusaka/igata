# W03: strict UTF-8 for one Unicode scalar

The [independent Verus model](w03_utf8_scalar.rs) defines scalar validity, width, UTF-8 encoding and an independently defined decoder. It covers one scalar at a time, not a byte stream. Valid scalar values run from 0 through U+10FFFF except the UTF-16 surrogate range. The decoder checks leading and continuation-byte ranges for all four widths, including the boundary restrictions for shortest forms, surrogates and the upper limit.

The proof goes in both directions. For every u32, an invalid scalar has no encoding; a valid scalar encodes to exactly its 1–4 byte width and decodes back to the original value. Conversely, **for any byte sequence** accepted as one scalar, that scalar is valid and encoding it again reproduces exactly the supplied bytes. The second direction matters: round-tripping only the encoder's own outputs would not rule out accepting a second representation of the same value.

[Four false postconditions](w03_utf8_scalar_negative.rs) are rejected separately: lambda fits one byte, an overlong representation of NUL is accepted, a surrogate can be encoded, and bytes representing a value above U+10FFFF are accepted. The [receipt](w03_utf8_scalar_evidence.json) carries exact source/verifier identities and diagnostic spans.

Run with pinned Verus 0.2026.12.27.fb52791, from `verification`:

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_utf8_scalar.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_utf8_scalar_negative.rs
```

The independent positive run has **18 verified, 0 errors**. The negative has **18 verified, 4 errors**, exit 1, at exactly the four intended postconditions. These are solver-reported counts, not a count of implemented opcodes or test cases.

[The string frame proof](w03_string_frame.md) separately handles a memory32 descriptor and **supplied** bytes. No runtime, Cargo dependency, UTF-16 encoder, sequence of scalars, memory allocation, two-child linking, fuel or actual generated Rust refinement is included in this theorem. The [ordinary two-child Unicode regression](../docs/verification-evidence/w03-env-children-hosted-observation.json) remains a separate test.
