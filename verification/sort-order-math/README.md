# Abstract deterministic source-size sort

The strict comparator orders exact source-size weights descending, then ordinals ascending. It is irreflexive, transitive and total on distinct job tuples. When each job ordinal is in range and its weight matches the original size vector, a strictly sorted sequence contains no duplicate ordinal.

For two sequences with equal length, exact same membership, validated source-index/weight mapping and strict sorting, their entire ordered sequences are equal: a differing position would force opposite strict comparisons after the common prefix. This establishes uniqueness conditional on the supplied sorted permutation premises, not existence nor execution of a sorting implementation.

Pinned Verus actual 7/0 and 7/5 exact intended postcondition failures (weight direction, equal-weight tie, duplicate ordinal, missing member, invalid weight). Exact named spans, source hashes and raw logs in receipt. Unrelated zero.

The actual Rust standard library sort, membership extraction, input/size validation, machine overflow, scheduling, file emission, host/runtime and performance remain separate.
