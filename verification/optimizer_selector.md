# Actual optimizer predicate cuts

This proof-only cut verifies the literal divisor guard used by the deferred-expression optimizer. It does not alter any ordinary compiler or emitted Rust source or dependency. The separate exact same-slot shape/index predicate was subsequently checked by Hosted Kani; see the [same-slot receipt](kani/optimizer_same_slot.md).

## Exact executable literal-divisor guard (verified)

The actual executable `safe_divisor(tag: u8, n: u64) -> bool` in `src/lower/expressions.rs` is consumed by the deferred division/remainder branch of `Expressions::emit`. `verify_optimizer_selector.py` requires the source file bytes to equal the recorded git revision, extracts the single function body and inserts it into a Verus overlay. Erasing the one proof-only prefix (a call to the independent low-word ABI lemma) must recover the exact body; the normal compiler is unchanged. The original source and independent specification are individually pinned by Git commit/path and SHA-256.

The proof applies to the eight integer division/remainder opcodes 0x6d–0x70 and 0x7f–0x82. It proves that the actual guard equals the independent source-side predicate, including decoding only the low 32 bits for i32; that guard true implies source division/remainder is nontrapping for every possible raw u64 left operand; and that guard false exhibits a trapping MIN witness, classified as zero-divisor or signed overflow as appropriate. The source classification is defined via the independent Wasm i32/i64 numeric semantics, not by executing the actual selector.

Local evidence in `optimizer_selector_initial_evidence.json`: compiler source revision `a7f7fb9044fd8afdb6a75090006235093ad0c999619c9e64776b601e12410924` and independent specification revision `dc9a02f04f7329923a68d669e92a55b64d94e494f420e0466651228ae1f0433c`; actual source-file SHA-256 `d2b1a1e8f604e897869f0439ea2532ba0b2c8d016ff47567d7a1af1cb11288f4`; exact body SHA-256 `808daefaff3fbf3e48b25a323a5854250696e37cf57b011e6cad75c0d64ff953`.

Verus 0.2026.12.27.fb52791 / Rust 1.100.1, `--crate-type lib --num-threads 1 --no-cheating --multiple-errors 10`:
- Positive: 105 verified, 0 errors, exit 0 (including 101 independent source obligations).
- Five deliberate actual-body mutations: i32 zero divisor allowed, checking the wrong full-width raw slot for i32 zero, i64 zero divisor allowed, allowing signed i32 MIN/-1, allowing signed i64 MIN/-1. Each: 104 verified, 1 error, exit 1, exactly the guard's independent-predicate postcondition rejected. No compile error, timeout, or unrelated diagnostic is accepted.

Reproduce with the pinned Verus binary and its toolchain environment:

```sh
python3 verification/verify_optimizer_selector.py --verus /path/to/verus --out /new/path/selector-proof
```

The runner re-extracts and pins the current actual source/spec commits, checks exact executable-body preservation, and records verification/diagnostic and artifact digests. A change to an admitted source body needs a new proof; a historical hash is not evidence of a later build.

## Exact executable comparison selector fragments (verified)

The same-value comparison Boolean predicate and left-literal mirror table from actual `reduce` are mechanically extracted without changing the compiler:
- exact tag-to-offset expression `let op = tag - if tag < 0x51 { 0x46 } else { 0x51 };`;
- exact `matches!(op, 0 | 6..=9)` Boolean subexpression for the same-value branch;
- exact `[0, 1, 4, 5, 2, 3, 8, 9, 6, 7][op as usize]` mirror lookup for the literal-left branch.

The proof covers all twenty signed/unsigned i32/i64 comparison opcodes. For every raw source value, comparing that value with itself produces the Boolean indicated by the extracted predicate. The executable mirror lookup maps to the independently specified mirrored source opcode, and exchanging operands produces the identical source comparison result for arbitrary raw values. The necessary precondition is semantic operand equality in the former branch; shape equality does not itself establish version/snapshot equality. The actual `u64::from(bool)` around the Boolean expression was not justified by the pinned Verus library and is **not** included in the verified fragment. The actual dispatch, subsequent bound reductions, and effect barriers are likewise not proven.

Local evidence `optimizer_comparison_initial_evidence.json` pins the actual compiler source revision `98dc475ca374f3ae2ab8922c9b23be1af5d1152cf68e6f7c2a0722dd611f1519` and independent semantics bytes unchanged from the roundtrip proof. Verus 0.2026.12.27.fb52791 / Rust 1.100.1, `--crate-type lib --num-threads 1 --no-cheating --multiple-errors 10`:
- Positive: 105 verified, 0 errors, exit 0 (including 101 independent source obligations).
- Three negative controls mutate the actual extracted Boolean predicate (EQ versus NE) or mirror table (signed and unsigned respectively). Each: 104 verified, 1 error, exit 1 on exactly the intended predicate/table postcondition.

```sh
python3 verification/verify_optimizer_comparison.py --verus /path/to/verus --out /new/path/comparison-proof
```

## Remaining obligations

The exact guard proves the optimizer's nontrapping literal predicate, **not**:
- that the actual call site supplies the correct operator tag or the actual semantic divisor (pending `Value::Bits` and slot/stack-version invariant);
- the native generated wrapping division/remainder operation's value correspondence or the actual `reduce` dispatch/rule selection, constant fold, and source value identity;
- the lifetime of deferred reads across local writes, flushes, drops, selects, effect/exception barriers, CFG boundaries, metering, or host operations;
- the general compiler, all Wasm instructions (including bit counts and narrow memory accesses), or runtime/host behavior.

The actual `reduce` same-slot expression uses an or-pattern and a match guard, which the pinned Verus rejects as unsupported syntax. No normalized substitute has been counted as verification of the executable statement. A separate exact ordinary-Rust/Kani check is documented in the [same-slot receipt](kani/optimizer_same_slot.md); its initial local preparation and subsequent successful Hosted bounded check are distinguished.
