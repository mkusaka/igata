# Abstract ordinal staged-prefix collector

Accept an in-range, not-yet-filled ordinal only while unsealed; the exact supplied validation outcome is stored. Drain only a contiguous success prefix into private abstract staged tokens. A bounded drain terminates at the end, missing slot or first validation error; distinct input arrivals are preserved exactly and unseen ordinals remain absent.

If any validation result is missing, finalize remains pending with prior visible tokens unchanged. If all outcomes have arrived, a success prefix covering every ordinal commits its ordered staged sequence; otherwise report the earliest validation error ordinal and its exact error token, leaving prior visible tokens unchanged. Sealing a complete state excludes late acceptance. An out-of-order example [2,0,1] stages [1,2,3], not arrival order.

Pinned Verus actual final 12/0 and 12/6 named exact intended failed postconditions, unrelated zero: duplicate insertion, missing result commit, later error priority, error commit, late sealed acceptance and arrival-order output. Historical first 12/0+12/6 solver outcomes were refused by the strict low-confidence trigger note gate. The next explicit-alias attempt had 11/1 and recommendation notes; no negative run. Only explicit equal ordinal triggers and proof range/witness assertions were corrected; original negative source unchanged. Exact prior and final raw logs and source deltas in receipt.

Finite abstract tokens, supplied valid arrivals and completion premises only. Not proof of actual worker progress, scheduler/backpressure/resource bounds, String data, real IO/error atomicity or source/performance equivalence.
