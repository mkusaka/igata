# Abstract assignment load sum and sufficient arithmetic bounds

From zero initial slot loads and exact minimum-load assignment, the sum of all loads equals every assigned input prefix weight sum. For any next job and any slot, old load plus next weight is at most S and machine maximum, provided exact total input weight is at most S, S is at most machine maximum, and the slot count/weight premises hold.

The exact natural-number sum of at most 2^64-1 many weights, each at most 2^64-1, fits in 2^128-1. Separately, when 0<=hot<=total, total>0, 0<=L<=256 and total<=floor(cap/(L+1)), each term hot*L and floor(total/2), and their sum, fits the supplied nonnegative cap. Instantiating cap=2^128-1 is a sufficient, not necessary, bound for rounded share numerator range.

Pinned Verus actual 31/0 (14 previously verified imported obligations and 17 new), and 31/5 exact intended negative postconditions, unrelated zero: omitted assigned weight, invalid individual-only and count-only bounds, removed rounding total cap, removed hot-subset bound. Exact sources and raw logs in receipt.

All source/parser/accounting and actual Rust machine arithmetic correspondence remains unproved. These mathematical premises are not asserted of actual host or generated artifacts. No overflow-checking implementation, allocation, code emission, runtime or performance claim.
