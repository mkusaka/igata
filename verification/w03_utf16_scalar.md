# W03: strict UTF-16 code units for one Unicode scalar

The [pure Verus model](w03_utf16_scalar.rs) defines an encoder and a separately defined decoder over sequences of 16-bit **code units**, not serialized bytes. For every `u32`, an invalid scalar has no encoding. A valid scalar in the BMP uses exactly one non-surrogate unit; a supplementary scalar uses a high surrogate followed by a low surrogate. Decoding those units returns the original scalar. Conversely, for *any* unit sequence accepted as one scalar, encoding it again reproduces exactly that sequence. The composition theorem shows a strictly accepted one-scalar UTF-8 sequence survives conversion through the UTF-16 model and back to the same UTF-8 bytes.

The [negative suite](w03_utf16_scalar_negative.rs) rejects four false claims: a supplementary scalar uses one unit, reversed surrogate units decode, an isolated high surrogate is a scalar, and U+E000 needs two units. At Verus 0.2026.12.27.fb52791 the independent runs reported **23 verified, 0 errors** and **23 verified, 4 errors** (exit 1, only the four intended postconditions). The 23 include the [18 UTF-8 obligations](w03_utf8_scalar.md); these counts are not additive. [Pinned source, tool, logs and exact spans](w03_utf16_scalar_evidence.json).

From `verification/` with the pinned verifier:

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_utf16_scalar.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_utf16_scalar_negative.rs
```

This does **not** prove native Rust Unicode routines, byte order, strings of multiple scalars, canonical ABI memory layout, allocation, or actual compiler/runtime refinement. No ordinary Cargo input changes and the historical W03 ordinary regressions are not counted here.
