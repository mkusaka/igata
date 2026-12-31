# Independent typed integer SIMD width-change projected steps

Use existing verified standard extend low/high, extmul low/high, pairwise extended addition and saturating narrow source values at a projected `SimdFrame`. Extend/pairadd consume one vector and extmul/narrow consume the ordered two vectors. A valid result replaces the consumed inputs with one Vector, advances pc once and preserves stack prefix, locals and Store. Invalid type, shape or width yields Invalid. No actual native/emitted SIMD, frame/fuel/trap, or complete compiler proof.

Pinned Verus 253/0 positive (246 prior obligations rechecked, seven observed additions), 253/6 strict false contracts with exactly the intended spans.
