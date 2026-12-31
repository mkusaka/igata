# Independent GC heap well-formedness preservation

The separate invariant checks paired type/layout and object/field list lengths, field declaration/storage compatibility and packed widths, and bounded field counts. A valid mutable exact-layout cell write retains the full invariant, not merely unrelated cell equality. On successful admissible allocation (explicit u32-sized field count), appending one object preserves existing valid reference identity and cast/type membership, all previous field storage validity, and the new object's layout/encoded field compatibility.

Actual Verus **185 verified, 0 errors, exit 0** (180 previous exact-layout heap slice obligations rechecked, five new), strict negative **185 verified, 5 intended false postconditions, exit 1**, no unrelated failures. Registry min185 positive/five intended negative. Exact source and verifier receipt in JSON.

The invariant is conditional on the resolved graph/layout and scalar/ref projection; it does not establish validation/canonical recursive-type derivation, native GC allocation/reclamation or concurrency, float/SIMD/extern fields, bulk array operations, or whole compiler/refinement. Ordinary Cargo/runtime unchanged.
