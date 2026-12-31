# Abstract stable minimum-load assignment

Given a nonempty set of load slots and an already ordered sequence of job tokens with natural weights, choose the unique minimum `(load,index)`, with the least index breaking ties. With all weights at most M, starting from zero loads, pairwise load spread is at most M after every assignment. Each assigned item retains its exact input ordinal/token and weight; each group is the stable projection of the assignment trace and its load is the weight sum. The first n<=k strictly positive inputs occupy exactly the first n groups, but zero-weight inputs do not guarantee that property.

Pinned Verus actual positive 14/0 and intended negative 14/4 (incorrect stable tie, nonminimum selection, omitted weight cap, incorrect zero-weight occupancy). All four are named failed postconditions, unrelated zero. Exact raw logs and source hashes are in the receipt.

This is only conditional mathematical assignment, not proof of actual sorted LPT input, machine overflow, worker execution, allocator memory, cancellation, emission, I/O, or performance/optimum.
