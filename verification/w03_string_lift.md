# W03: normalized string-lift budget, range and text outcomes

The [model](w03_string_lift.rs) begins after the fixed per-value work charge and successful length decoding, with a normalized pointer, length, wide/narrow mode, positive alignment and byte memory. If length times width exceeds machine size, the first failure is a bounds error. If the work charge (twice the byte size) overflows, the failure is a resource limit. If the charge is representable but exceeds the budget, the debit fails without changing the budget. Otherwise it is applied **before** checking the span: a later range error or invalid UTF-16 does not refund it. This is transient component work, not instruction fuel or a promise that callers expose the budget.

The composition accepts any observations satisfying the [emitted debit contract](w03_debit.md) and, after a successful debit, the [emitted span contract](w03_span.md). It relates those observations to separate mathematical size, bounds and priority conditions. The [UTF-16LE model](w03_utf16le_stream.md) proves an accepted wide result re-encodes to the exact selected bytes. A narrow result is only those bytes; UTF-8/Latin-1 decoding is not modeled.

The retained historical generated string arm and the later component runtime template share a 716-byte prefix through range selection, but their entire arms **do not match**. The later template adds an optimized ASCII path. See the [exact source identities and verifier receipt](w03_string_lift_evidence.json). Neither the actual native decoder nor the complete lifting code, pointer conversion, initial cost or allocator is proved. No ordinary Cargo changes.

Positive **45 verified, 0 errors**, including 43 reused obligations. The [four false priority/refund claims](w03_string_lift_negative.rs) yield **45 verified, 4 errors** (exit 1), only at the specified postconditions.

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_string_lift.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_string_lift_negative.rs
```
