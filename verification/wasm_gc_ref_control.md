# Independent GC reference identity and cast control

The resolved GC eq-reference domain is projected with an explicit shared qualifier. i31 equality uses the masked low31 representation, not the original high bit. Objects compare by exact identity, not field shape or structural type equivalence. Null equals null and is detected by ref.is_null; ref.as_non_null either preserves the non-null reference or traps on null.

For a valid reference and resolved target type, br_on_cast and br_on_cast_fail have complementary branch/fallthrough decisions based on target membership; both preserve the same reference operand. Nullable target admits a null reference; nonnullable target does not. This is the reference/branch decision projection only, not actual label, stack, type refinement or generated CFG mapping.

Actual Verus **18 verified, 0 errors, exit 0** (12 prior GC ref obligations rechecked, six new); strict negative **19 verified, 7 intended false postconditions, exit 1**, including one extra witness check and no unrelated errors. Registry minimum 18 positive / seven intended negatives. Exact source and commands in the evidence JSON.

No proof of recursive type graph validation, actual generated/native GC operations or shared concurrent reference identity/locking; no ordinary Cargo/runtime changes.
