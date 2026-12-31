# Abstract strict buffered byte threshold

A nonempty pending sequence of natural-weight fragments flushes only on an explicit boundary or when its computed weight sum exceeds the cap. Equality alone is retained. If pending sums were each at most the cap, after appending at most one fragment and applying this rule, both pending sums are again at most the cap. Explicit boundary empties both; simultaneous flush emits cold then hot, without empty files and preserving the old emitted prefix.

Each newly emitted buffered part is at most cap plus the appended fragment weight, not necessarily at most cap. Starting empty, all event prefixes maintain both pending bounds. Direct file groups are separate.

Pinned Verus actual 10/0 and 10/5 exactly named intended postcondition failures, unrelated zero: erroneous equality flush, forbidding an oversized appended part, keeping pending on boundary, wrong hot-first order, emitting empty boundary part. Exact source and raw logs in receipt.

Conditional natural-number math, not proof of actual String byte accounting, usize overflow, threshold/extraction correspondence, direct group emission, IO/failure/cancellation, file size cap, allocation, RSS, runtime or performance.
