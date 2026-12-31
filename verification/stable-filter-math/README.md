# Abstract ordered append events and stable bucket filtering

Given a finite ordered sequence of valid signature/id append events, eager bucket append and stable filter-prefix give exactly the same per-signature sequences, including duplicate ids and order. The independent proof also establishes concatenation across ordered segments and equal-prefix preservation. A concrete witness gives [9,2,9,7] and independent other-signature and empty buckets.

Actual existing pinned Verus corrected positive 6/0; negative 6/6 exact named failed postconditions, no unrelated diagnostics. Initial positive 5/1 was rejected: the equal-prefix lemma needed explicit subrange index facts. The corrected proof added five local proof-only facts; contracts and negative source unchanged. The receipt preserves the exact refused prior source/log and fresh exact base64 raw log bytes with SHA-256.

This conditional mathematical prerequisite does not establish actual compiler equivalence. The ordered event trace and signature mapping are premises. Actual module traversal, canonical parent-chain semantics, validation/error order, reachable closure, observer counts, implementation and performance remain separate and unproved.
