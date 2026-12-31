# Abstract canonical touched-slot writeback schedule

Scan the exact touched bitmap in ascending index order, appending only true entries. At every prefix the schedule count equals the number of marked entries, members are bounded, strictly ascending and unique, with membership iff the corresponding prefix bit is true. The full scan produces a complete valid schedule for the prior frozen SSA writeback model.

Composed with the prior pure raw-slot frame and frozen sequential writeback proofs, the constructed complete schedule yields exactly the original sequential modeled raw final frame for valid bounded assignments, with abstract external context unchanged. Intermediate observer restrictions still apply.

Pinned Verus actual 26/0 (18 previously verified imported obligations and 8 new) and 26/5 exact intended postcondition failures, unrelated zero: omitted touched slot, included untouched, duplicate, descending, out-of-range. First attempt was an ensures-block parse error, no solver/negative result; only required delimiter comma corrected. Exact original and final source hashes and logs in receipt.

No proof of actual emitter/source or actual bitmap extraction, native frame/Trap/fuel barrier, IO, scheduling, allocation or measured performance.
