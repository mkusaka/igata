# W03: strict UTF-16LE byte streams

The [Verus model](w03_utf16le_stream.rs) adds serialization and parsing of arbitrarily long sequences to the [single-scalar UTF-16 model](w03_utf16_scalar.md). It does not assume the input came from its encoder. For every sequence of `u32` values, encoding rejects invalid scalars; otherwise its output has the predicted byte length and decoding returns the original sequence. In the opposite direction, every accepted byte stream re-encodes to **exactly the bytes supplied**. The empty input denotes an empty sequence. A zero code unit denotes U+0000, not a terminator.

Each modeled word read checks that two complete bytes exist before reading them, assembles them low byte first, and a high surrogate requires another complete word. A lone low surrogate, or a high surrogate followed by only zero or one remaining byte, cannot be accepted as one scalar. The prefix theorem holds for *any* suffix: an encoded scalar consumes exactly its own two or four bytes, preserving the suffix. This is a bounds result in the sequence model, not a memory-safety certificate for a production parser.

The [negative suite](w03_utf16le_stream_negative.rs) rejects byte-order reversal, ignoring an odd trailing byte, accepting a split surrogate, and adding an empty-string terminator. Verus 0.2026.12.27.fb52791: **34 verified, 0 errors**; negative **34 verified, 4 errors** at only the four intended postconditions. The 34 include 23 previously reported by the scalar proof. [Pinned source identities, raw output and guarded-run receipt](w03_utf16le_stream_evidence.json).

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_utf16le_stream.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_utf16le_stream_negative.rs
```

No native Rust encoder, ABI allocation, fuel, guest memory or emitted-component equivalence is proved here. There is no change to ordinary Cargo or its runtime cost.
