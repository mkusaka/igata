# Independent exact-kind GC array bulk cut

For resolved exact layouts, array.len reads the projected array length, and array.fill encodes the given field once into the selected range. Source/destination range checks use mathematical addition of u32 starting index and count, without wraparound. A valid array.copy reads from the old source snapshot and preserves old-source semantics even when the same array overlaps; cells outside the destination span and other objects/store metadata are unchanged. A valid zero-count copy preserves the old state exactly; null and out-of-bounds traps retain the entire prior projected state.

The copy theorem is intentionally limited to the same resolved field storage kind. Static covariant reference subtype/layout validation is not inferred from that cut.

Actual Verus **187 verified, 0 errors, exit 0** (180 previous heap obligations rechecked, seven new), strict negative **187 verified, 8 intended false postconditions, exit 1**, zero unrelated errors. Registry minimum187 positive/eight intended negatives. Exact input/source and verifier commands are pinned in the evidence JSON.

Full heap invariant composition, array new_data/elem/default and general subtyping, actual native/generated GC, allocation/reclamation and shared ability, and whole compiler refinement remain separate. Ordinary Cargo/runtime unchanged.
