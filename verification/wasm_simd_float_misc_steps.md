# Independent float SIMD misc relation projection

Use already verified float sign, comparison, standard min/max and restricted relaxed min/max at a vector-only projected `FloatVecFrame`. Shape/order is checked, valid accepted result preserves prefix/locals/Store and advances pc once, different admissible outcomes remain distinct Next states. `OutsideProvenDomain` is deliberately not `InvalidShape`, `RejectedChoice`, a Wasm trap, or a result: ordinary nonstandard relaxed-min/max NaN cases remain unproved. This is not a native process configuration or mixed float scalar frame, emitted code, resource semantics, or compiler-wide proof.

Pinned Verus 448/0 positive (438 prior obligations rechecked, ten observed additions), 448/9 strict intended false contracts without warnings. Prior positive 448/0 with a ghost enum inconsistent-field warning is retained; field labels only were renamed and exact rerun used without warning suppression.
