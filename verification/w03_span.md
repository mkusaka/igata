# W03: one emitted component span check

For any positive alignment `a`, the [verified historical Rust helper](w03_span.rs) computes the half-open byte span for an offset `p`, length `n` and memory size `memory`. If `p` is a multiple of `a` and the **mathematical** sum `p + n` does not exceed the memory size, it returns exactly `Ok(p..p+n)`. Otherwise it returns exactly `Err(Trap::MemoryOutOfBounds)`, including when the machine addition would overflow. A span ending exactly at the boundary is valid, including an aligned empty span at the end. The helper takes only integer values and returns a range; it neither receives nor reads a byte buffer. This is not a proof that its callers access only that range.

The [provenance checker](check_w03_span.py) removes only the return binder and ghost contract. The resulting 222 bytes, real result alias, out-of-bounds constant and [full emitted Trap enum](w03_debit.md) matched the same pinned historical generated crate, including all 11 generated files and separately pinned Cargo lock and ordinary driver. The proof verifies the real `checked_add`, `is_multiple_of` and range construction, not substitute implementations. It explicitly does not establish the `a=0` case or that every caller supplies a positive alignment.

The [negative suite](w03_span_negative.rs) ignores alignment, rejects exact-boundary spans, or replaces checked addition with wrapping addition. The identical contract failed only at the three intended postconditions. **Positive 9 verified, 0 errors; negative 10 verified, 3 errors, exit 1**. These separate crate-level counts include common support and are not additive coverage. [Exact sources, spans and raw guarded results](w03_span_evidence.json).

```sh
python3 -B check_w03_span.py
# With the exact historical generated guest, pass: --guest /path/to/guest
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_span.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_span_negative.rs
```

This is an isolated historical generated helper, not current-compiler regeneration, full guest linkage, Wasm lowering equivalence, or a proof about real memory accesses. It changes no ordinary Cargo or runtime source.
