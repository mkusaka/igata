# Independent exact-layout GC heap field and allocation cut

The model takes validated resolved GC object layouts and projects scalar i32/i64 and reference fields, packed i8/i16 storage, and struct/array cell access. Packed writes retain only the appropriate low bits and reads distinguish signed/unsigned extension from plain fields. A valid mutable write changes one encoded cell and leaves metadata, the unrelated cells/objects and the independent store unchanged. Null reference or array out-of-bounds produces the specified trap with the entire projected prior state. Proper allocation appends a new object identity and encoded fields, preserving all previously allocated objects and fields.

Actual Verus **180 verified, 0 errors, exit 0** (161 prior core + 12 independent GC refs rechecked, seven new), strict negative **182 verified, 10 intended false postconditions, exit 1**, two extra fixture checks and no unrelated errors. Registry minimum 180 positive and 10 intended negatives. Exact source and proof commands in the evidence JSON.

This is a conditional exact-layout cut. Full heap type/shape invariant preservation, nominal subtype-derived layouts, float/SIMD/extern fields, array default/data/elem/copy/fill, allocation failure, actual generated/native GC or shared concurrent object behavior, and whole compiler refinement remain separate. No ordinary Cargo or runtime changes.
