# W03: an entire memory32 list of UTF-8 arguments

The [Verus model](w03_argument_list.rs) checks an arbitrary-length sequence of argument strings, an already chosen location for the outer descriptor and the contiguous inner descriptor table, and one payload pointer per argument. It does not invent an allocator or assume a Rust encoder succeeded. It sizes each payload from the sum of its source scalar widths.

The generic frame lemma applies a sequence of edits **in order**. If they fit and their nonempty regions do not overlap, it proves that every region contains the intended final bytes, memory length stays constant, and every byte outside all regions is preserved. A zero-sized payload does not reserve bytes. A list with zero elements still has an eight-byte outer descriptor.

Applied to `list<string>`, the four-byte-aligned outer descriptor stores a u32 table pointer and the **number of elements**. The eight-byte record at `table + 8*i` stores the ith payload's pointer and **UTF-8 byte length**, not the scalar or list-element count. For every valid index, the proof reads back those fields and decodes the entire stored byte region to exactly the original ith scalar sequence. It assumes a memory32-sized memory, representable u32 lengths, valid source scalars, and an in-bounds, disjoint placement plan. It is a theorem about that plan, not actual allocation, canonical lift/lower, child linking, fuel, globals or executable compiler refinement.

The [strict controls](w03_argument_list_negative.rs) distinguish outer count vs. payload length, inner scalar vs. byte count, and rejection of an overlapping planned table and descriptor. The positive fixture used inside the negative file establishes a nonvacuous plan containing a two-byte, one-scalar string.

Run from `verification` with the pinned Verus 0.2026.12.27.fb52791:

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_argument_list.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_argument_list_negative.rs
```

The [accepted receipt](w03_argument_list_evidence.json) is **42 verified, 0 errors** for the positive (35 prior items included); negative **44 verified, 3 errors**, exit 1, only the three designated postconditions. The negative file contains two additional successful witness lemmas. The [two earlier negative attempts](w03_argument_list_negative_preflight.json) are **failures**, not extra intended rejections; their unexpected helper assertions were fixed without changing the three false conclusions or the positive source.

The [ordinary two-child fixture](../docs/verification-evidence/w03-env-children-hosted-observation.json) remains a test, separate from these abstract theorems. No normal Cargo or production source changes are required.
