# Exact ordinary SIMD whole-vector uniqueness control

The full positive theorem in wasm_simd_float_unique already proves exact 16-byte equality for ordinary vectors in which every scalar operation is non-NaN. The attempts to reject a transparent, deliberately false negation of that theorem encountered solver rlimit; neither is counted (recorded in its earlier receipt). This separate cut addresses that diagnostic boundary without weakening the positive theorem or avoiding a real verification run.

The two opaque predicates are proved exactly equal to the original fully quantified admissible ordinary/non-NaN premise and full output byte equality. The wrapper reveals these identical definitions and calls the original generalized proof. An admitted vector result witness and the concrete non-vacuous zero-vector case are also separately proven. The following negative uses only the proved equivalent opaque predicates, not a new assertion or assumed false premise.

Actual Verus **423 verified, 0 errors, exit 0** (418 prior whole-vector obligations rechecked, five new); strict negative **423 verified, 1 intended false postcondition, exit 1**, zero unrelated errors. Together with the three independently replayed basic controls, all four intended logical properties now have accepted strict controls. Both previous resource-limited transparent attempts remain unaccepted historical outcomes.

No claim of native/generated SIMD, full compiler correspondence, or ordinary NaN uniqueness. No runtime/Cargo changes.

Exact whitespace-only re-admission: removed one trailing ASCII space; the original verified source/receipt is retained. Fresh actual positive 423/0 and strict negative 423/1 replay on the normalized source have the new exact input SHA recorded in the receipt.
