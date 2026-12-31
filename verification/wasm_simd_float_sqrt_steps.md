# Independent sqrt unary relation projected step

Instantiate the verified f32x4/f64x2 sqrt value relation into `UnaryRelationFrame<S>` with arbitrary abstract Store S: exact unary vector result/pc/prefix/locals/Store, total witness, all allowed ordinary choices preserved as distinct successors when different. The prior deterministic or all non-NaN-result cut proves unique result and rejects any wrong proposed value under those conditions. Invalid shape remains distinct from rejected choice. No actual emitted/native frame, mixed scalar, process-level choice or runtime fuel/trap, or compiler-wide proof.

Pinned Verus 433/0 positive (422 sqrt-whole and five generic unary prior obligations rechecked, six observed additions), 433/6 strict intended false postconditions without warnings.
