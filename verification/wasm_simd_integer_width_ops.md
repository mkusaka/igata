# Independent standard integer SIMD width-change values

Standard signed/unsigned `extend_low/high` uses exact source lane and signed interpretation; `extmul_low/high` multiplies those source values and proves exact widened modular bit representation. Pairwise extended additions at byte/halfword sources read adjacent lanes and preserve exact signed/unsigned sums at double width. Narrowing concatenates the two vectors and saturates the signed input value to the output lane range (even unsigned narrow reads signed source). Each arbitrary valid result lane exactly reads back its source-indexed mathematical result and the result vector is valid.

Pinned Verus 246/0 positive (232 earlier obligations rechecked, 14 observed additions), 246/8 intended false postconditions. Initial negative E0659 ambiguity is retained, corrected by exact existing module qualification only. No emitted/native SIMD, frame/fuel, or compiler-wide proof.
