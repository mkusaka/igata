# W03: Latin-1 lifting and the ASCII shortcut

In the historical emitted component's untagged Latin-1 branch, each input byte maps to one scalar with the same value. The later runtime template sends all-ASCII bytes through the UTF-8 constructor unchanged and explicitly transcodes non-ASCII Latin-1. A byte sequence that happens to look like multibyte UTF-8 is **not** decoded as UTF-8 on the non-ASCII Latin-1 path.

The [independent model](w03_latin1.rs) proves the two paths agree for every byte sequence. It relates a direct one- or two-byte encoder to the [strict UTF-8 scalar/text specification](w03_utf8_text.md). The result has one Unicode scalar per input byte in original order. Its UTF-8 byte length equals the input length plus the number of bytes at least 0x80. The UTF-8 result is byte-for-byte identical to the input **if and only if** all bytes are ASCII. This includes empty input, embedded NUL, and all byte values through 0xFF.

The [four false claims](w03_latin1_negative.rs) cover preserving a high byte, merging UTF-8-looking bytes into one scalar, terminating at NUL, and adding a terminator to empty input. Positive **43 verified, 0 errors** (35 reused); negative **43 verified, 4 errors**, only the intended postconditions. Exact raw diagnostics, including the two earlier failed positive attempts, are in the [receipt](w03_latin1_evidence.json). Exact old emitted and later template source ranges are recorded as anchors, not as proof of either native iterator, allocation capacity, Unicode constructor or compiler pipeline.

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_latin1.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_latin1_negative.rs
```

No ordinary Cargo dependency or executable source changes.
