# W03: one emitted component work-budget debit

The [verified function](w03_debit.rs) is the actual 120-byte `debit` function from a retained historical generated Rust crate. The [checker](check_w03_debit.py) removes only its ghost return binder and postcondition, then compares the entire recovered function against its pinned byte range. The complete emitted 26-variant `Trap` enum (including its derives), result alias and resource-limit constant are copied verbatim from the same crate. All four ranges and the entire guest's 11 emitted files plus its separately pinned lock and ordinary driver matched the [historical manifest](w03_discriminant_origin.json) during this verification.

For every initial `usize` budget and charge, a charge no greater than the initial budget returns `Ok(())` and leaves exactly the difference. A larger charge returns **`Err(Trap::ResourceLimitExceeded)`** and leaves the original budget unchanged. The contract is stated without using the implementation's `checked_sub`, `ok_or` or `LIMIT`. A checked caller chains zero, full and insufficient charges. This is the component work/allocation budget, **not** Wasm execution fuel.

The [three executable mutations](w03_debit_negative.rs) leave the contract intact but subtract zero instead of the cost, return the wrong trap, or overwrite the budget on failure. Verus 0.2026.12.27.fb52791 reported **7 verified, 0 errors** for the original; the separate negative crate reported **8 verified, 3 errors**, exactly the intended postconditions, exit 1. These are raw crate-level verifier obligation counts, not a count of compiler transformations. [Source identities, exact ranges, raw output, and guards](w03_debit_evidence.json).

From `verification/`:

```sh
python3 -B check_w03_debit.py
# Optionally add --guest /path/to/exact/historical/guest to check all 13 files.
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_debit.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_debit_negative.rs
```

The historical guest's ordinary regression succeeded with 26 assertions; it did not individually establish that every use of this helper executed. This proof does not establish correctness of all its charge calculations, a full compiler transformation, the current compiler's output identity, overall guest memory behavior, or native execution of the annotated crate. No ordinary Cargo source or runtime code is changed.
