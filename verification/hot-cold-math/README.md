# Abstract hot/cold class budget and stable assignment

For positive class counts H,C and 2<=L<=H+C, the feasible hot slot interval is [max(1,L-C),min(H,L-1)]. With total integer weight T>0, 0<=hot<=T and L>=0, the proportional rounded share is in [0,L] and its scaled rounding error is at most floor(T/2). Clamping the share gives 1<=n<=H and 1<=L-n<=C, with total package count exactly L.

Stable class partition preserves exact token/weight at each original ordinal, total count and weight sum. Same-class distinct ordinals have strictly increasing class-local indices, including repeated equal tokens. Composing this partition with the exact previous stable min-load assignment proof, with all weights strictly positive and bounded by M, both classes nonempty and feasible slot budget, preserves all class-local traces and group weight sums; all L groups are occupied and each class load spread is <=M.

Pinned Verus actual 28/0 (14 imported previous obligations plus 14 new) and 28/5 exactly named negative postconditions, unrelated zero: missing upper clamp, missing lower feasibility, incorrect tie rounding, removed duplicate ordinal, incorrect zero-weight total positivity. Exact source and raw logs are in the receipt.

Only mathematical conditional properties, not a proof of actual u128/usize arithmetic, source partition correspondence, actual generated files, execution ordering, allocator RSS, runtime/compilation performance or optimality. Zero-weight, empty/uniform profile and machine overflow boundaries remain separate.
