# WAT-derived contracts for a historical generated arithmetic block

The [adapter](generate_w03_realloc_contract.py) consumes a pinned WAT instruction slice **and** the two actual emitted Rust assignments, not a prewritten result for a function name. The source side executes eleven typed operations on symbolic i32 stack words. It remembers the word written by `local.tee` and the final operand-stack word. The target side independently parses the restricted Rust expression grammar (literal scratch indices, u32 wrapping add/subtract, narrowing, zero extension and bitwise AND) and tracks slot definitions across both writes. Unifying those trees infers the entry-role mapping and checks all repeated reads, writes and their order.

From the observed indices it computes the minimum safe scratch length as **maximum index + 1**. From the WAT expression trees it generates a postcondition as two updates of the original sequence, keeping every other slot and the length unchanged. It adds the independently checked conversion lemmas and a theorem connecting this contract to the eleven-step source interpreter. Removing the proof wrapper/annotations leaves the exact 213 executable bytes of both historical occurrences. The [generated overlay](w03_realloc_contract.rs) is recomputed and compared byte-for-byte by default.

[The proof client](w03_realloc_contract_consumer.rs) guards arbitrary input lengths, proves that a too-short slice was not touched, and uses the contract to establish the two output words and unchanged adjacent state in a nonempty canonical case. [False clients](w03_realloc_contract_consumer_negative.rs) check omission of the minimum length, an incorrect arithmetic output, and an incorrect change to an unrelated slot. The [receipt](w03_realloc_contract_evidence.json) includes strict derivation controls and Verus verification. Rechecked bridge/model obligations are not new coverage counts.

```sh
python3 -B generate_w03_realloc_contract.py
# Add --guest /path/to/exact/retained/historical/guest to recheck the complete emitted tree.
# --write /path/to/fresh/proof-overlay.rs creates only a new file, never inside that guest.
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_realloc_contract.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_realloc_contract_consumer.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_realloc_contract_consumer_negative.rs
```

This adapter intentionally rejects any other artifact, spelling, input/output-role arrangement or expression language, including syntactically valid but unknown inputs. The actual guest is not rewritten and no dependency enters ordinary Cargo. The example client uses verification sources, not a new source-free binary package. There is no proof here of arbitrary Wasm CFG annotation, general loop inference, a current native instance, global read/write, fuel, the enclosing allocator, or another guest. The [previous historical equivalence cut](w03_realloc_slots.md) is the reusable bridge, not separate evidence for a second profile.

Actual pinned run: generated proof 184 verified / 0 errors; client graph 186 / 0; false clients 186 / 3 (one missing precondition and two incorrect postconditions only). The first client attempt was 185 / 1 before supplying five constant arithmetic calculations, without any change to the consumer's contract or executable code. All raw diagnostics are retained in the receipt.
