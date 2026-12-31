# Independent sqrt nearest-even via squared midpoints

Scale every finite nonnegative input into exact integer units of the minimum subnormal. A square root in those same units has squared magnitude equal to the input magnitude times the scale unit. No irrational-valued sqrt operator or floating approximation is assumed. Compare that exact radicand with squared adjacent midpoints (equivalently compare four times the radicand with the square of the sum of neighboring representable magnitudes).

The proof constructs the largest representable index whose squared magnitude is at most the radicand, establishes exact nearest-even midpoint acceptance and uniqueness, and proves representable exact-square roundtrips and the finite upper bound. Signed zero and positive infinity are preserved; negative nonzero and NaN use the ordinary/deterministic NaN relation. All f32/f64 patterns admit an output, with unique allowed result except ordinary NaN nondeterminism.

Actual Verus **402 verified, 0 errors, exit 0** (383 prior exact rational rounding obligations rechecked, 19 new), strict negative **404 verified, 8 intended false postconditions, exit 1** (two extra fixture checks), no unrelated diagnostics. Initial run 400/3 failed only nonlinear exact-square proof hints, corrected by explicit mathematical premises and the exact square identity without changing any theorem. Raw log hashes and exact sources are pinned in the evidence JSON.

Independent source-only midpoint relation; no native/generated floating sqrt implementation correspondence, SIMD/relaxed operations, full floating environment/runtime or compiler refinement. Registry min402 positive/eight intended negatives. No ordinary Cargo/runtime changes.
