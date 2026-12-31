# W03: one emitted numeric-load helper, little-endian zero extension

The [verified historical function](w03_number.rs) initializes an 8-byte array with zeros, copies the input slice into its prefix, and calls Rust's actual `u64::from_le_bytes`. For every slice of length 0 through 8, it returns exactly the independent mathematical little-endian value of the zero-padded bytes. This includes empty input (zero) and full-width input (no padding). The precondition is explicit; neither safety on longer input nor its satisfaction at every call site is established.

From the retained historical component the [checker](check_w03_number.py) compares the exact 150 bytes of the nested `load::number`, the complete generated manifest, lock and ordinary driver. Erasing the named return, contract and one ghost lemma call recovers the captured function exactly. The proof imports the fixed Vstd's [published byte-conversion lemmas](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/bytes.rs) and uses its [standard slice contract](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/std_specs/slice.rs). These standard-library specifications are part of the trusted verifier dependencies; this is not a proof of Rust's standard library. No local assumption, external-body declaration or executable fallback is introduced.

The initial unchanged-body proof failed at its result contract (4 verified, 1 error). Relating Vstd's byte representation to the independent shift-and-OR specification discharged the positive: **14 verified, 0 errors**. The [final three executable mutants](w03_number_negative.rs) use nonzero padding, reverse all input bytes before interpreting the array, or skip copying a full-width input. The same contract is rejected at all three intended clauses. A prior negative using `from_be_bytes` was unsupported by this pinned verifier, not a failed postcondition, and is not counted. The [receipt](w03_number_evidence.json) includes both earlier outputs and exact differences.

```sh
python3 -B check_w03_number.py
# Optionally add --guest /path/to/exact/historical/guest for the complete actual tree.
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_number.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_number_negative.rs
```

No normal Cargo input was changed. The mixed-width caller, guest-wide lowering, native library correctness and freshly regenerated compiler output are outside this result.
