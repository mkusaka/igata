# Independent GC array bulk / heap invariant composition

This composes the already proved exact-layout heap well-formedness invariant with the independently proved exact-storage-kind array bulk operations, sharing one resolved GC/heap module. Reversing the single import-header retarget and deleting the exact appended proof recovers the prior five-lemma heap invariant source byte for byte.

For valid exact-layout array.fill, the encoded value and every other field preserve the heap shape and field type invariant. For array.copy with identical projected source/destination storage kind, each copied field comes from a well-formed old-source cell; overlapping same-array copies retain that snapshot property. Every other field, heap type/layout metadata and store state remains well-formed. This is a conditional invariant for the validated projection, not a proof of covariance/subtype graph derivation or actual native GC.

Actual Verus **194 verified, 0 errors, exit 0** (187 previous bulk + five previous heap invariant checks rechecked, two new), strict negative **194 verified, 3 intended false postconditions, exit 1**, covering fill, copy and same-array overlapping copy, with no unrelated errors. Registry minimum194 positive/three intended negatives. Exact hash/command and source composition receipt are in the evidence JSON.

Actual native/generated heap and GC allocation/reclamation/error behavior, shared concurrency and mixed whole compiler refinement remain unproved here. No ordinary Cargo/runtime changes.
