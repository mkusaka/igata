# Abstract ordered file-prefix publication and reverse rollback

The finite-state model assumes a unique destination per change and exact backup content token or old absence. An ordered successful prefix updates exactly its destination values. Reversing every applied change restores original content/absence if modeled restore operations all succeed. The attempt model keeps an explicit error/keep-stage flag iff any modeled restore fails; it does not assert restoration after failure. The concrete witness includes both newly created and previously existing file.

Existing pinned Verus actual positive 12/0; negative 12/4 exact named failed postconditions, unrelated zero. Source digests, resource observations and complete base64 raw log bytes in the receipt.

This is a conditional mathematical model, not a source-linked IO proof or an atomic publication claim. Actual concurrent readers/writers, directory metadata, path checks, backup/rename/remove/copy/link effects, filesystem errors, rollback fault recovery, compiler semantics and performance remain unproved.
