# Abstract eager/lazy ordered worklist simulation

A mathematical reference keeps explicit eager signature buckets; a lazy projection keeps immutable ordered base buckets plus drain bits. The relation requires identical pending sequences and exact observer trace, with each eager bucket equal either to the base sequence or empty. Initialization, push/drain/LIFO-pop step simulation, and induction over any fixed admissible action sequence preserve the relation, including exact pop output and order. Repeated drain does not append again. A concrete witness preserves duplicate ids and LIFO order rather than a mere reachable set.

Actual existing pinned Verus positive 9/0; negative 9/6 (six exact named failed postconditions, no unrelated diagnostics or unknown/timeout). The receipt records source hashes, commands, constraints and complete raw log bytes in base64.

This is a conditional abstract prerequisite, not a claim about igata's compiler behavior. Exact actual bucket construction and parent/canonical duplicate semantics, valid worklist actions, reachability closure, parser and validation/error selection, forwarded/import/direct/operator count observations, and empty-pop/loop mapping still require source-linked proof and independent tests. No implementation or performance improvement is asserted.
