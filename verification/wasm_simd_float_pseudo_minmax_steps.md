# Independent typed standard SIMD pmin/pmax step

The previously verified exact-bit standard pseudo-min/max value (separate from standard or relaxed min/max) is linked to the vector-only projected `FloatVecFrame`. Valid ordered top two vectors yield exactly the unique already proven pseudo-min/max result, replace operands by the result, preserve prefix, locals and Store and advance pc once. Invalid input shape and rejected output differ. No actual emitter/native/mixed scalar frame, runtime choice/trap/fuel, or general compiler preservation proof.

Pinned Verus 429/0 positive (425 prior obligations rechecked, four observed additions), 429/7 exactly intended false contracts without warnings.
