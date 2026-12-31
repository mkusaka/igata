# W03: abstract memory32 string descriptor and payload

This Verus proof models a **supplied** byte string in a 32-bit linear address space. Given an eight-byte descriptor aligned to **four** bytes, a u32 payload pointer, a length representable as u32, sufficient space, and a descriptor that does not overlap a nonempty payload, it proves a two-region byte-frame property. The pointer is not assumed eight-byte aligned. Empty payloads need no separate storage and may designate a boundary. Arithmetic on positions and sizes is mathematical; the proof never grants a host capability.

[`put_string`](w03_string_frame.rs) first splices the supplied bytes at the payload pointer, then writes the descriptor: a little-endian u32 pointer followed by a little-endian u32 byte length. The theorem proves the two decoded fields, the exact eight descriptor bytes and exact payload bytes, unchanged memory length, and unchanged value of **every** byte outside both regions. It reuses the [previously proved little-endian word model](w03_seed_frame.rs); this reuses a byte encoding, not the seed capability or that result's eight-byte alignment rule.

The [negative cases](w03_string_frame_negative.rs) are deliberately wrong: return two Unicode characters rather than six UTF-8 bytes, put the byte length in the pointer field, or append a NUL into surrounding memory for an empty payload. Each fails at its own designated postcondition. The [receipt](w03_string_frame_evidence.json) contains exact source/tool identities and raw positive/negative output.

Run in `verification` with the project's pinned Verus 0.2026.12.27.fb52791:

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_string_frame.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_string_frame_negative.rs
```

The positive has **9 verified, 0 errors** (includes the 4 previously verified word-model obligations). The negative has **9 verified, 3 errors**, exit 1, exclusively the expected three postcondition failures. Neither adds an ordinary Cargo dependency. The model admits arbitrary bytes: when they are UTF-8, the descriptor length is the supplied UTF-8 byte count; it does **not** prove UTF-8 validity, decoding, actual encoder behavior, or UTF-16/compact encodings. It also does not prove allocation, lists of strings, child-memory identity, trapping, fuel, actual host/lowering code or compiler refinement. The [26-assertion native two-child regression](../docs/verification-evidence/w03-env-children-hosted-observation.json) is separate evidence and is not counted as a proof.
