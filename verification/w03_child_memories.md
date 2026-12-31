# W03: two abstract child memories

Two different child names need not denote different memories. [This independent Verus model](w03_child_memories.rs) accepts a sequence of memories and a **caller-supplied** map from child labels to resolved memory indices. It never discovers, creates or validates the actual component linker's map.

A successful guarded capture checks the two mappings exist and differ, then applies the [proved string descriptor/payload update](w03_string_frame.md) in the writer's memory. It establishes that **every other memory identity** is unchanged (including all bytes of the designated sibling). Captures into the two distinct identities commute: either order still satisfies the second capture's preconditions and gives exactly the same sequence of memories. The windows may use the same numeric addresses in different memories.

If the child indices map to the same memory, this *model of a private update* rejects that precondition; it does not assert a production host must trap. A constructive witness shows why: for different labels `0` and `1` both resolved to memory 0, an unguarded modeled write really changes the byte the other label reads, from 0 to `0x61`. No promise about a child that aliases the writer follows from the noninterference theorem.

Run with the project's pinned Verus 0.2026.12.27.fb52791, in `verification`:

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_child_memories.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_child_memories_negative.rs
```

The [receipt](w03_child_memories_evidence.json) records **13 verified, 0 errors** including 9 prior obligations. The [three negatives](w03_child_memories_negative.rs) each fail their designated postcondition: names alone imply privacy; a genuinely aliased observer sees the old byte; a disjoint sibling was overwritten. Expect **13 verified, 3 errors**, exit 1. A timeout, compile error or unexpected rejection is not accepted.

No new runtime or Cargo dependency. General module graph extraction, actual alias resolution, allocator effects, fuel, traps, resource transfer, real host invocations and actual generated-component refinement remain unproved here. The [ordinary two-child fixture and deliberate alias mutation](../docs/verification-evidence/w03-env-children-hosted-observation.json) are separate empirical evidence.
