//! Deliberate false IEEE roundTiesToEven result contracts.
mod wasm_float_rounding;
use vstd::prelude::*;
use wasm_float_rounding::*;
use wasm_float_rounding::wasm_float_numeric::*;
use wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;

verus! {

proof fn incorrect_half_min_subnormal_rounds_away_from_zero()
    ensures round_ties_even(FloatFormat::F32,ExactMagnitude{negative:false,numerator:1,denominator:2},small_subnormal(FloatFormat::F32,1,false)),
{ lemma_round_half_min_subnormal_rejects_odd(FloatFormat::F32,false); }

proof fn incorrect_midpoint_rounds_to_odd_subnormal64()
    ensures round_ties_even(FloatFormat::F64,ExactMagnitude{negative:true,numerator:3,denominator:2},small_subnormal(FloatFormat::F64,1,true)),
{ lemma_round_subnormal_tie_even(FloatFormat::F64,true); }

proof fn incorrect_midpoint_can_reject_even_subnormal32()
    ensures !round_ties_even(FloatFormat::F32,ExactMagnitude{negative:false,numerator:3,denominator:2},small_subnormal(FloatFormat::F32,2,false)),
{ lemma_round_subnormal_tie_even(FloatFormat::F32,false); }

proof fn incorrect_exact_signed_zero_can_lose_sign()
    ensures round_ties_even(FloatFormat::F64,ExactMagnitude{negative:true,numerator:0,denominator:1},signed_zero(FloatFormat::F64,false)),
{
    lemma_signed_zero_order(FloatFormat::F64);lemma_round_signed_zero(FloatFormat::F64,true,1);
}

proof fn incorrect_exact_representable_value_can_change()
    ensures round_ties_even(FloatFormat::F32,ExactMagnitude{negative:false,numerator:1,denominator:1},small_subnormal(FloatFormat::F32,2,false)),
{
    let v=small_subnormal(FloatFormat::F32,1,false);
    lemma_small_subnormal_examples(FloatFormat::F32,false);lemma_round_exact_value(v,1);
}

proof fn incorrect_below_overflow_midpoint_already_overflows()
    ensures ({
        let fmt=FloatFormat::F64;let max=scaled_magnitude(max_finite(fmt));let ulp=finite_max_ulp(fmt);
        round_overflows(fmt,ExactMagnitude{negative:false,numerator:2*max+ulp-1,denominator:2})
    }),
{lemma_overflow_midpoint(FloatFormat::F64,false);}

proof fn incorrect_overflow_midpoint_rounds_to_largest_finite()
    ensures ({
        let fmt=FloatFormat::F32;let max=scaled_magnitude(max_finite(fmt));let ulp=finite_max_ulp(fmt);
        round_ties_even(fmt,ExactMagnitude{negative:false,numerator:2*max+ulp,denominator:2},max_finite(fmt))
    }),
{lemma_overflow_midpoint(FloatFormat::F32,false);}

proof fn incorrect_overflow_midpoint_rejects_signed_infinity()
    ensures ({
        let fmt=FloatFormat::F64;let max=scaled_magnitude(max_finite(fmt));let ulp=finite_max_ulp(fmt);
        !round_ties_even(fmt,ExactMagnitude{negative:true,numerator:2*max+ulp,denominator:2},signed_infinity(fmt,true))
    }),
{lemma_overflow_midpoint(FloatFormat::F64,true);}
}
