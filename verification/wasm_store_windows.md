# Local-store windows in the optimizer

There are two separate rules in [`simplify`](../src/fold.rs): fuse a same-local `set; get` to `tee; nop`, and erase a superseded store without erasing the instruction that produced its input. The [proof](wasm_store_windows.rs) uses the [independent instruction interpreter](wasm_semantics.rs), not the compiler's slot executor. The [receipt](wasm_store_windows_evidence.json) identifies the complete optimizer source and both rule bodies.

* **Set/get fusion.** Starting at a typed, reachable `local.set j; local.get j` with a value on the stack, the rewritten two steps reach the same complete frame: the PC advances two slots, local `j` receives that value, the operand stack equals its entry stack, and all memory/global state is unchanged. The intermediate stacks are *not* equal. A control-flow edge into the second instruction is not covered: an explicit witness distinguishes the old `get` from `nop` when execution starts there.
* **Superseded store.** For **adjacent** writes to the same local, each independently either `set` or `tee`, the old `set` may become `drop` and the old `tee` may become `nop`. The second write must still have a well-typed operand. The proof covers all four combinations and arbitrary valid input frames. The first rewritten step preserves input consumption but can leave a different local until the second write; it cannot be observed early under this theorem. Intervening reads, a stop/trap before the overwrite, and an overwrite to another local are not covered.

Six [negative controls](wasm_store_windows_negative.rs) demand equality for a changed read index, the wrong stack action for each old write, a different overwrite destination, an incoming edge to the middle, and an early observation. The positive proof supplies a concrete unequal-state witness for each. The controls are not new compiler test runs. The source-level proof does not establish the visitor's liveness/branch-barrier computation, full compiler correctness, native execution, Wasm instruction fuel or trap-checkpoint equivalence.

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 wasm_store_windows.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 wasm_store_windows_negative.rs
```

Pinned result: 176 verified / 0 errors in the ordinary proof graph; 176 verified / 6 expected postcondition errors in the negative graph. The original 175 / 1 attempt is retained, not counted as success.
