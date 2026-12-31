# Complete memory32 fill outcome, including address wrap

This [source-level proof](wasm_contiguous_fill_wrap.rs) closes the nonwrapping-prefix limit of the [previous fill slice](wasm_contiguous_fill.md). It uses the same exact 14-instruction WAT decoder and independent Wasm evaluator. Let **N** be the unsigned count if nonzero, or 2³² if it is zero; the loop always attempts its first store. Let **L** be the current byte length of memory 0.

* If **L < 2³²**, the count actually written is the smaller of **N** and the number of bytes from the start address to **L** (zero if the start is already out of bounds). If the count is exhausted, the function returns the updated pointer. Otherwise the next store traps, preserving exactly the completed byte writes.
* If **L = 2³²**, every u32 address is valid. All **N** writes succeed; the pointer is advanced modulo 2³². A write at `0xffff_ffff` can therefore be followed by one at zero. With a zero input count, every byte is written once and the returned pointer equals its entry value.
* Every mutation is a low-byte store. Any byte outside the one or two affected intervals keeps its initial value; neighboring memories and all globals retain their entry state. This holds at every successful prefix, not just at return.

The proof composes the linear-prefix theorem with one explicit last-address iteration and a second linear segment, so it does not assume wrapping pointer arithmetic is equivalent to an unbounded integer. The four-gibibyte memory in the examples is a symbolic sequence, not an allocation. Bounds in the evaluator are proof-step counts, not runtime fuel. Production batch planning, generated Rust and native execution are not verified by this result.

See the [negative controls](wasm_contiguous_fill_wrap_negative.rs) and [receipt](wasm_contiguous_fill_wrap_evidence.json).

Pinned actual results: 185 verified / 0 errors and 185 verified / 5 intended postcondition errors. The original guard-stopped attempt (no Verus summary) and its two observed open postconditions are retained; neither counts as a pass. The complete-cycle claim also has an explicit visit/injectivity proof, not just a final byte-value comparison.
