# Width of every reachable numeric read in a checked canonical layout

[The proof](w03_number_tree.rs) takes a finite table of type/layout nodes, not native interpreter or compiler state. A parent may refer only to lower-numbered children. Unit, scalar, descriptor, product and sum nodes have local layout evidence. The admissible word widths are four and eight. All numerical positions are mathematical integers.

For each product field, a certificate records its start and the end of the preceding prefix. The start must be the *first* aligned offset at or after that end; the new end is the start plus the child's size. The whole product is rounded to its maximum alignment. Neither the bound of any selected field nor its inclusion in the root is assumed. A prefix induction derives those bounds. For a sum, the tag width follows the actual historical thresholds, its declared alignment and maximum payload are checked against all children, and the payload starts one aligned unit after the base. The proof rules out an overlap between tag and selected payload. The child inherits absolute alignment, not just an aligned relative offset.

A selectable path supplies node IDs, member choices and base positions. It must follow the local field/arm equations but need not supply any global bound. Induction over any path proves that every selected node is inside its root, is aligned, and has strictly decreasing IDs. For a scalar, sum tag, or either half of a string/list descriptor at *any* selected node, the requested byte count is 1 through 8 and the [admitted leaf read](w03_number_callers.md) agrees with the exact numerical zero-padding frame. This includes a checked, concrete nonempty path: in `Product(Bool, Sum(Bool, Pair))` with four-byte words, the second product field starts at byte 4, the second sum arm at 8, and the pair tail reads bytes [12,16).

The [seven false claims](w03_number_tree_negative.rs) cover missing/excess padding, an incorrect tag width, reading an entire descriptor as a scalar, the wrong tail start, sum payload at its tag, and ignoring padding of a selected product field. The [receipt](w03_number_tree_evidence.json) records the initial modular-alignment proof failure and the final exact diagnostic locations, no timeouts accepted. Verification totals include rechecked dependencies.

This is a proof of normalized **provided and checked** finite layout evidence along the path. It does not assert that native `T::layout`, `load`, tag decoding, recursive traversal or every caller constructs such evidence; it does not establish Rust `usize` overflow handling, flattening, fuel, allocation, linking, native execution, or whole-compiler equivalence. The admitted historical caller inventory is unchanged.

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_number_tree.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_number_tree_negative.rs
```