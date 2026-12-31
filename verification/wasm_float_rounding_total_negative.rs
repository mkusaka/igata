//! False contracts for the general nearest-even totality/uniqueness cut.
mod wasm_float_rounding_total;
use vstd::prelude::*;
use wasm_float_rounding_total::*;
use wasm_float_rounding_total::wasm_float_rounding::*;
use wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;

verus! {

proof fn incorrect_valid_rational_has_no_result(fmt:FloatFormat,x:ExactMagnitude)
    requires exact_well_formed(x),
    ensures forall |out:FloatBits| !#[trigger] round_ties_even(fmt,x,out),
{
    lemma_round_rational_total_unique(fmt,x);
}
proof fn incorrect_valid_rational_allows_distinct_results(fmt:FloatFormat,x:ExactMagnitude)
    requires exact_well_formed(x),
    ensures exists |a:FloatBits,b:FloatBits| a!=b&&#[trigger] round_ties_even(fmt,x,a)&&#[trigger] round_ties_even(fmt,x,b),
{
    lemma_round_rational_total_unique(fmt,x);
}
proof fn incorrect_argmin_can_ignore_closer_candidate(fmt:FloatFormat,x:ExactMagnitude,b:nat)
    requires exact_well_formed(x),b<=max_finite_index(fmt),
    ensures exists |i:nat| i<=b&&#[trigger] index_distance(fmt,x,i)<index_distance(fmt,x,best_index(fmt,x,b)),
{lemma_best_index_minimum(fmt,x,b);}
proof fn incorrect_adjacent_candidates_share_parity(i:nat)
    ensures index_even(i)==index_even(i+1),
{lemma_adjacent_parity(i,i+1);}
proof fn incorrect_general_midpoint_chooses_odd()
    ensures rounded_rational(FloatFormat::F32,ExactMagnitude{negative:false,numerator:3,denominator:2})==small_subnormal(FloatFormat::F32,1,false),
{
    let fmt=FloatFormat::F32;let x=ExactMagnitude{negative:false,numerator:3,denominator:2};
    lemma_small_subnormal_examples(fmt,false);lemma_round_subnormal_tie_even(fmt,false);lemma_round_rational_total_unique(fmt,x);
    assert(rounded_rational(fmt,x)==small_subnormal(fmt,2,false));
}
proof fn incorrect_general_overflow_midpoint_finite()
    ensures ({
        let fmt=FloatFormat::F64;let max=scaled_magnitude(max_finite(fmt));let ulp=finite_max_ulp(fmt);
        rounded_rational(fmt,ExactMagnitude{negative:false,numerator:2*max+ulp,denominator:2})==max_finite(fmt)
    }),
{
    let fmt=FloatFormat::F64;lemma_max_finite(fmt);lemma_scaled_magnitude_nonnegative(max_finite(fmt));
    let x=ExactMagnitude{negative:false,numerator:2*scaled_magnitude(max_finite(fmt))+finite_max_ulp(fmt),denominator:2};
    lemma_overflow_midpoint(fmt,false);lemma_round_rational_total_unique(fmt,x);
    assert(rounded_rational(fmt,x)==signed_infinity(fmt,false));
}
proof fn incorrect_general_zero_can_lose_negative_sign()
    ensures rounded_rational(FloatFormat::F64,ExactMagnitude{negative:true,numerator:0,denominator:17})==signed_zero(FloatFormat::F64,false),
{
    let fmt=FloatFormat::F64;let x=ExactMagnitude{negative:true,numerator:0,denominator:17};
    lemma_signed_zero_order(fmt);lemma_round_signed_zero(fmt,true,17);lemma_round_rational_total_unique(fmt,x);
    assert(rounded_rational(fmt,x)==signed_zero(fmt,true));
}
pub proof fn lemma_seven_thirds(fmt:FloatFormat,negative:bool)
    ensures rounded_rational(fmt,ExactMagnitude{negative,numerator:7,denominator:3})==small_subnormal(fmt,2,negative),
{
    let out=small_subnormal(fmt,2,negative);let x=ExactMagnitude{negative,numerator:7,denominator:3};
    lemma_small_subnormal_examples(fmt,negative);lemma_magnitude_at_most_max(out);lemma_max_finite(fmt);
    assert(scaled_magnitude(max_finite(fmt))>=2&&finite_max_ulp(fmt)>0);
    assert(!round_overflows(fmt,x));
    assert(round_distance(x,out)==1);
    reveal(round_ties_even);
    assert forall |other:FloatBits| #![trigger round_distance(x,other)] float_format(other)==fmt&&finite(other)
        implies round_distance(x,out)<=round_distance(x,other)
            &&(round_distance(x,out)==round_distance(x,other)&&scaled_magnitude(out)!=scaled_magnitude(other)==>even_significand(out)) by {
        let m=scaled_magnitude(other);
        if m<=2{}else{assert(m>=3);}
    }
    assert(round_ties_even(fmt,x,out));
    lemma_round_rational_total_unique(fmt,x);
}
proof fn incorrect_nonrepresentable_rational_rounds_to_farther_value()
    ensures rounded_rational(FloatFormat::F32,ExactMagnitude{negative:false,numerator:7,denominator:3})==small_subnormal(FloatFormat::F32,1,false),
{lemma_seven_thirds(FloatFormat::F32,false);lemma_small_subnormal_examples(FloatFormat::F32,false);}
proof fn incorrect_nonrepresentable_negative_rational_flips_sign()
    ensures rounded_rational(FloatFormat::F64,ExactMagnitude{negative:true,numerator:7,denominator:3})==small_subnormal(FloatFormat::F64,2,false),
{lemma_seven_thirds(FloatFormat::F64,true);lemma_small_subnormal_examples(FloatFormat::F64,true);lemma_small_subnormal_examples(FloatFormat::F64,false);}
}
