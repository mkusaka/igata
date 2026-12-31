# W03: complete UTF-8 text in a memory32 descriptor

The [independent model](w03_utf8_text.rs) composes the [single-scalar UTF-8 theorem](w03_utf8_scalar.md) with the [memory32 descriptor and payload theorem](w03_string_frame.md). There is no fixed bound on the number of scalar values in its sequence theorems. Placing a sequence into memory requires sufficient memory32 capacity.

Encoding folds over scalar values, concatenating each shortest-form UTF-8 encoding; any invalid scalar rejects the whole sequence. Decoding instead follows each lead byte's width, rejects an invalid/truncated chunk and decodes the rest. Induction establishes both directions: valid text round-trips and the byte length equals the sum of the scalar widths; every accepted byte sequence re-encodes to the **exact** original bytes. U+0000 is data, not a terminator. The empty text has no payload bytes.

The composed descriptor theorem assumes valid scalar values and a capacity/disjointness predicate expressed using the **sum of their widths**, not an assumption that an encoding or allocator succeeded. It proves the stored u32 pointer and byte count, exact UTF-8 payload, decoding back to the entire source scalar sequence, unchanged memory length and preservation of every byte outside the two regions.

The [negative controls](w03_utf8_text_negative.rs) make three false claims: an invalid interior surrogate is ignored, an interior NUL truncates text, and empty text contributes a NUL byte. Each is rejected on its own postcondition. [Pinned identities and exact output](w03_utf8_text_evidence.json) are recorded separately from the [ordinary W03 runtime regression](../docs/verification-evidence/w03-env-children-hosted-observation.json).

In `verification`, with Verus 0.2026.12.27.fb52791:

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_utf8_text.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_utf8_text_negative.rs
```

Expected: positive **35 verified, 0 errors** (includes 18 scalar + 9 byte-frame obligations, not 27 additional results); negative **35 verified, 3 errors**, exit 1. This proof concerns mathematical sequences, not CPU/memory complexity, actual UTF-8 Rust code, allocation, lists of strings, host behavior, canonical lift/lower implementation, UTF-16 or generated-artifact equivalence. No ordinary build dependency changes.
