# Local copy elimination: exactly what changes after two instructions

The optimizer's [`copies` pass](https://github.com/mkusaka/igata/blob/3b629a51d28477dbfa3c4271938eed2bd402962073dbb15bdff1e180e750c6ff/src/fold.rs#L14-L76) remembers a preceding local read and versioned definitions. It clears that information at recorded starts and barriers. If the current destination is the same slot as that source, or it records the same source/version, the pass keeps the original two instruction positions but rewrites the following **adjacent** patterns:

| Original pair | Replacement | Final operand-stack effect |
|---|---|---|
| `local.get src; local.set dst` | `nop; nop` | unchanged |
| `local.get src; local.tee dst` | `local.get src; nop` | append the source value |

The [local transformation proof](wasm_copy_elision.rs) runs both sides for two steps in the existing independent Wasm semantics at any valid program counter, with arbitrary stack, typed local values and store. It checks both typed local indices, requires equal input values for elimination, and preserves the code length and all unrelated instruction positions. For a self-copy equality follows immediately. Here `src` is the get's effective index at this elimination step; proving an earlier get-rewrite by itself is separate. For two different local IDs value equality is a **precondition**; a version table or the name of an alias alone is not evidence. The source local-set/tee updates the destination even when its *value* stays the same. The post-state still has exactly the same locals, stack, memory, globals and program counter. Typed reads/writes and nops do not trap in this two-instruction model.

The boundary *between the get and the set* is observably different: original `get` pushes a value, whereas the first replacement is a nop. We prove this difference rather than claiming instruction-by-instruction stack equivalence. The theorem applies with no jump to the interior, externally visible intermediate frame, interruption or changed accounting; validating those constraints in the optimizer and preserving its fuel/checkpoint implementation are distinct obligations.

[Negative cases](wasm_copy_elision_negative.rs) cover a stale recorded value for both patterns, erroneously popping the tee result, identical intermediate stacks, and omitting local validation. Under Verus, the positive was 168 verified and zero errors, and the negative suite reported the five expected postconditions only (168 verified, five errors). Totals include rechecking the shared semantics. The [receipt](wasm_copy_elision_evidence.json) distinguishes exact source anchoring, verified relational results and false claims. It does **not** prove the BTreeMap's version tracking, straight-line/barrier analysis, selection or a current generated native artifact. The [separate real 11-instruction artifact](w03_realloc_slots.md) is not claimed to use this rule.

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 wasm_copy_elision.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 wasm_copy_elision_negative.rs
```