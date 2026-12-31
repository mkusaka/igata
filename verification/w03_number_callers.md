# Historical Component numeric reads: caller obligations and boundaries

The [checked call inventory](check_w03_number_callers.py) enumerates every textual call on the **one pinned historical generated library**, not a general Rust call graph. It first checks the actual complete emitted-file manifest, ordinary lock/driver and the exact [150-byte numeric helper](w03_number.md). Its four call sites are:

| Historical `src/lib.rs` | Slice passed to `number` | Required fact |
|---|---|---|
| 1083, sum tag | `bytes[..discriminant(ts.len())]` | The [count contract](w03_discriminant.md) gives 1, 2 or 4. The parent slice must cover it. |
| 1091, string/list pointer | `bytes[..word]` | The parent must cover the first word; the admitted word is 4 or 8 bytes. |
| 1092, string/list length | `bytes[word..]` | This is the **entire tail**, not `word..2*word`. Exact descriptor size `2*word` bounds it to one word. |
| 1094, scalar default | `bytes` | `T::layout` for admitted scalars, flag groups and handles gives 1, 2, 4 or 8. Here the passed slice must have that size. |

Unit does not read. Product and sum recurse on explicitly sized child slices at 1078/1087; the sum also reads its tag first. There are six other `load` calls. Five pass memory sliced by a successful `span` using the selected layout size (1768, 2031, 4527, 5692, 6142). One uses an indexed element slice of the layout size, after checked total-size multiplication and bounds checks (1316). The static LOWER/LIFT signature tables in this exact artifact contain **only 4-byte** words. The 8-byte descriptor theorem is mathematical, not observation of a second ordinary component. Reading a scalar yields the little-endian byte value here; later signed or semantic interpretation is not part of this stage.

The [conditional proof](w03_number_callers.rs) composes the F7 count/width relation with the F16 padded little-endian word. It proves that each admitted leaf slice is bounded by eight, indexes only its own bytes and supplies zero for absent high bytes. The two descriptor slices reconstruct the original frame in order. Two memories that agree only over the read interval produce the same numerical value. These are implications **when** the supplied slice and layout meet their premises, not verification that native callers always establish those premises. In particular, a width of eight does not make a 17-byte descriptor safe, nor does a valid width make a too-short slice safe.

The [negative obligations](w03_number_callers_negative.rs) test those two mistakes, a wrong tag width at 256 and a 16-byte scalar classification. The [receipt](w03_number_callers_evidence.json) records exact input/source/output identities, prior failed attempts, and strict diagnostics. Dependency obligations are included in Verus totals, not counted as new compiler coverage.

```sh
python3 -B check_w03_number_callers.py /path/to/exact/retained/historical/guest
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_number_callers.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_number_callers_negative.rs
```

Not established here: recursive native layout computation, the creation/availability of every slice, usize arithmetic/overflow, actual allocator, output vector, all component traps or whole input/output refinement. The ordinary crate and its build graph are unchanged.