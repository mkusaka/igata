//! Independent IEEE roundTiesToEven relation over nonnegative rational
//! magnitudes expressed in units of the minimum subnormal. No native float
//! operation or implementation-selected approximate answer is used.
#[path="wasm_float_numeric.rs"]
pub mod wasm_float_numeric;
use vstd::prelude::*;
use wasm_float_numeric::*;
use wasm_float_numeric::wasm_float_bits::*;

verus! {

pub ghost struct ExactMagnitude {
    pub negative:bool,
    pub numerator:int,
    pub denominator:int,
}
pub open spec fn exact_well_formed(x:ExactMagnitude)->bool {
    x.numerator>=0&&x.denominator>0
}
pub open spec fn max_finite(fmt:FloatFormat)->FloatBits {
    match fmt {FloatFormat::F32=>FloatBits::F32(0x7f7f_ffff),FloatFormat::F64=>FloatBits::F64(0x7fef_ffff_ffff_ffff)}
}
pub open spec fn finite_max_ulp(fmt:FloatFormat)->int {
    two_power((2*exponent_bias(fmt)-1) as nat)
}
pub open spec fn signed_infinity(fmt:FloatFormat,negative:bool)->FloatBits {
    let positive=float_from_raw(fmt,infinity_magnitude(fmt));
    if negative{float_neg(positive)}else{positive}
}
pub open spec fn int_abs(x:int)->int {if x<0{-x}else{x}}
pub open spec fn round_distance(x:ExactMagnitude,v:FloatBits)->int {
    int_abs(scaled_magnitude(v)*x.denominator-x.numerator)
}
pub open spec fn even_significand(v:FloatBits)->bool {
    (float_magnitude(v) as int)%2==0
}
// Overflow threshold is MAX + half of its ulp (not just MAX).
// At the threshold the tie rounds to the next binade, represented by
// infinity when that exponent is no longer finite.
pub open spec fn round_overflows(fmt:FloatFormat,x:ExactMagnitude)->bool {
    2*x.numerator >= (2*scaled_magnitude(max_finite(fmt))+finite_max_ulp(fmt))*x.denominator
}

// For finite candidates compare *exact rational distances* against every
// finite representable magnitude. Distinct equal-distance candidates require
// even low significand bit. Sign of rounded zero is carried independently.
// This specifies permitted outputs; totality/uniqueness over every rational
// is a separate theorem, not assumed as an axiom.
#[verifier::opaque]
pub open spec fn round_ties_even(fmt:FloatFormat,x:ExactMagnitude,out:FloatBits)->bool {
    exact_well_formed(x)&&float_format(out)==fmt&&
    if round_overflows(fmt,x) {
        out==signed_infinity(fmt,x.negative)
    }else{
        finite(out)&&float_sign(out)==x.negative&&
        forall |other:FloatBits| #![trigger round_distance(x,other)]
            float_format(other)==fmt&&finite(other)
            ==> round_distance(x,out)<=round_distance(x,other)&&
                (round_distance(x,out)==round_distance(x,other)
                    && scaled_magnitude(out)!=scaled_magnitude(other) ==> even_significand(out))
    }
}

pub proof fn lemma_max_finite(fmt:FloatFormat)
    ensures finite(max_finite(fmt)),float_format(max_finite(fmt))==fmt,!float_sign(max_finite(fmt)),
        float_magnitude(max_finite(fmt)) as int==(infinity_magnitude(fmt) as int)-1,
        scaled_magnitude(max_finite(fmt))==(2*fraction_unit(fmt)-1)*finite_max_ulp(fmt),
        finite_max_ulp(fmt)>0,
{
    match fmt{
        FloatFormat::F32=>{
            assert((0x7f7f_ffffu32&0x7fff_ffffu32)==0x7f7f_ffffu32&&(0x7f7f_ffffu32&0x8000_0000u32)==0)by(bit_vector);
            assert(0x7f7f_ffffint/8388608==254&&0x7f7f_ffffint%8388608==8388607)by(compute_only);
        },
        FloatFormat::F64=>{
            assert((0x7fef_ffff_ffff_ffffu64&0x7fff_ffff_ffff_ffffu64)==0x7fef_ffff_ffff_ffffu64
                &&(0x7fef_ffff_ffff_ffffu64&0x8000_0000_0000_0000u64)==0)by(bit_vector);
            assert(0x7fef_ffff_ffff_ffffint/4503599627370496==2046&&0x7fef_ffff_ffff_ffffint%4503599627370496==4503599627370495)by(compute_only);
        }
    }
    lemma_two_power_positive((2*exponent_bias(fmt)-1) as nat);
}
pub proof fn lemma_magnitude_at_most_max(v:FloatBits)
    requires finite(v),
    ensures scaled_magnitude(v)<=scaled_magnitude(max_finite(float_format(v))),
{
    let m=max_finite(float_format(v));lemma_max_finite(float_format(v));
    assert(float_magnitude(v)<=float_magnitude(m));
    lemma_bit_magnitude_equals_dyadic_order(m,v);
}

pub proof fn lemma_exact_no_overflow(v:FloatBits,d:int)
    requires finite(v),d>0,
    ensures !round_overflows(float_format(v),ExactMagnitude {negative:float_sign(v),numerator:scaled_magnitude(v)*d,denominator:d}),
{
    let fmt=float_format(v);let m=scaled_magnitude(v);let max=scaled_magnitude(max_finite(fmt));let ulp=finite_max_ulp(fmt);
    lemma_max_finite(fmt);lemma_magnitude_at_most_max(v);
    assert(2*(m*d)<(2*max+ulp)*d)by(nonlinear_arith) requires m<=max,ulp>0,d>0;
}

// If the input magnitude is exactly representable, round-to-nearest accepts
// that precise value and no distinct magnitude or wrong sign is permitted.
pub proof fn lemma_round_exact_value(v:FloatBits,d:int)
    requires finite(v),d>0,
    ensures round_ties_even(float_format(v),ExactMagnitude {negative:float_sign(v),numerator:scaled_magnitude(v)*d,denominator:d},v),
        forall |out:FloatBits| #[trigger] round_ties_even(float_format(v),ExactMagnitude {negative:float_sign(v),numerator:scaled_magnitude(v)*d,denominator:d},out)
            ==>out==v,
{
    let fmt=float_format(v);let m=scaled_magnitude(v);
    let x=ExactMagnitude{negative:float_sign(v),numerator:m*d,denominator:d};
    lemma_scaled_magnitude_nonnegative(v);lemma_exact_no_overflow(v,d);
    assert(m*d>=0)by(nonlinear_arith) requires m>=0,d>0;
    assert(round_distance(x,v)==0);
    reveal(round_ties_even);
    assert forall |other:FloatBits| #![trigger round_distance(x,other)] float_format(other)==fmt&&finite(other)
        implies round_distance(x,v)<=round_distance(x,other)
            &&(round_distance(x,v)==round_distance(x,other)&&m!=scaled_magnitude(other)==>even_significand(v)) by {
        let o=scaled_magnitude(other);
        if round_distance(x,other)==0 {
            assert(o*d==m*d);
            assert(o==m)by(nonlinear_arith) requires o*d==m*d,d>0;
        }
    }
    assert(round_ties_even(fmt,x,v));
    assert forall |out:FloatBits| #[trigger] round_ties_even(fmt,x,out) implies out==v by {
        assert(round_distance(x,out)<=round_distance(x,v));
        let o=scaled_magnitude(out);
        assert(o*d==m*d);
        assert(o==m)by(nonlinear_arith) requires o*d==m*d,d>0;
        lemma_bit_magnitude_equals_dyadic_order(v,out);
        lemma_sign_magnitude_identity(v,out);
    }
}

pub proof fn lemma_round_signed_zero(fmt:FloatFormat,negative:bool,d:int)
    requires d>0,
    ensures round_ties_even(fmt,ExactMagnitude{negative,numerator:0,denominator:d},signed_zero(fmt,negative)),
        forall |out:FloatBits| #[trigger] round_ties_even(fmt,ExactMagnitude{negative,numerator:0,denominator:d},out)
            ==>out==signed_zero(fmt,negative),
{
    let z=signed_zero(fmt,negative);
    lemma_signed_zero_order(fmt);
    lemma_scaled_magnitude_nonnegative(z);
    assert(float_format(z)==fmt&&float_sign(z)==negative&&finite(z));
    let m=scaled_magnitude(z);
    assert(m==0);
    assert(m*d==0)by(nonlinear_arith) requires m==0;
    let x=ExactMagnitude{negative,numerator:0,denominator:d};
    assert(ExactMagnitude{negative:float_sign(z),numerator:scaled_magnitude(z)*d,denominator:d}==x);
    lemma_round_exact_value(z,d);
    assert(round_ties_even(fmt,x,z));
    assert forall |out:FloatBits| #[trigger] round_ties_even(fmt,x,out) implies out==z by {
        assert(round_ties_even(float_format(z),ExactMagnitude{negative:float_sign(z),numerator:scaled_magnitude(z)*d,denominator:d},out));
    }
}

// A concrete arithmetic tie between zero and the smallest positive
// subnormal rounds to zero in either destination format, with source sign.
pub proof fn lemma_round_half_min_subnormal(fmt:FloatFormat,negative:bool)
    ensures round_ties_even(fmt,ExactMagnitude{negative,numerator:1,denominator:2},signed_zero(fmt,negative)),
{
    let z=signed_zero(fmt,negative);let x=ExactMagnitude{negative,numerator:1,denominator:2};
    lemma_signed_zero_order(fmt);lemma_scaled_magnitude_nonnegative(z);lemma_max_finite(fmt);
    lemma_magnitude_at_most_max(z);
    let max=scaled_magnitude(max_finite(fmt));let ulp=finite_max_ulp(fmt);
    lemma_two_power_gap(0,(2*exponent_bias(fmt)-1) as nat);
    assert(ulp>=2);assert(max>=0);
    assert(!round_overflows(fmt,x));
    assert(even_significand(z)&&round_distance(x,z)==1);
    reveal(round_ties_even);
    assert forall |other:FloatBits| #![trigger round_distance(x,other)] float_format(other)==fmt&&finite(other)
        implies round_distance(x,z)<=round_distance(x,other)
            &&(round_distance(x,z)==round_distance(x,other)&&scaled_magnitude(z)!=scaled_magnitude(other)==>even_significand(z)) by {
        lemma_scaled_magnitude_nonnegative(other);
        let o=scaled_magnitude(other);
        if o==0{}else{assert(o>=1);}
    }
}

pub open spec fn small_subnormal(fmt:FloatFormat,bits:u64,negative:bool)->FloatBits {
    let p=float_from_raw(fmt,bits);
    if negative{float_neg(p)}else{p}
}

pub proof fn lemma_small_subnormal_examples(fmt:FloatFormat,negative:bool)
    ensures ({
        let one=small_subnormal(fmt,1,negative);let two=small_subnormal(fmt,2,negative);
        float_format(one)==fmt&&float_format(two)==fmt&&finite(one)&&finite(two)
        &&float_sign(one)==negative&&float_sign(two)==negative
        &&scaled_magnitude(one)==1&&scaled_magnitude(two)==2&&!even_significand(one)&&even_significand(two)
    }),
{
    match fmt{
        FloatFormat::F32=>{
            assert((1u32&0x7fff_ffffu32)==1u32&&(2u32&0x7fff_ffffu32)==2u32
                &&(1u32&0x8000_0000u32)==0&&(2u32&0x8000_0000u32)==0)by(bit_vector);
        },
        FloatFormat::F64=>{
            assert((1u64&0x7fff_ffff_ffff_ffffu64)==1u64&&(2u64&0x7fff_ffff_ffff_ffffu64)==2u64
                &&(1u64&0x8000_0000_0000_0000u64)==0&&(2u64&0x8000_0000_0000_0000u64)==0)by(bit_vector);
        }
    }
    let p=float_from_raw(fmt,1);let q=float_from_raw(fmt,2);
    assert(float_format(p)==fmt&&float_format(q)==fmt);
    assert(float_magnitude(p)==1u64&&float_magnitude(q)==2u64&&!float_sign(p)&&!float_sign(q));
    lemma_float_sign_ops(p,p);lemma_float_sign_ops(q,q);
    let one=small_subnormal(fmt,1,negative);let two=small_subnormal(fmt,2,negative);
    assert(float_magnitude(one)==1u64&&float_magnitude(two)==2u64);
    assert(float_format(one)==fmt&&float_format(two)==fmt&&float_sign(one)==negative&&float_sign(two)==negative);
    lemma_float_magnitude_decomposes(one);lemma_float_magnitude_decomposes(two);
    assert(exponent_field(one)==0&&fraction_field(one)==1&&exponent_field(two)==0&&fraction_field(two)==2);
}

// Magnitudes 1 and 2 are adjacent subnormal values. At their exact rational
// midpoint, even magnitude 2 is admissible and odd magnitude 1 is rejected.
pub proof fn lemma_round_subnormal_tie_even(fmt:FloatFormat,negative:bool)
    ensures round_ties_even(fmt,ExactMagnitude{negative,numerator:3,denominator:2},small_subnormal(fmt,2,negative)),
        !round_ties_even(fmt,ExactMagnitude{negative,numerator:3,denominator:2},small_subnormal(fmt,1,negative)),
{
    let one=small_subnormal(fmt,1,negative);let two=small_subnormal(fmt,2,negative);
    let x=ExactMagnitude{negative,numerator:3,denominator:2};
    lemma_small_subnormal_examples(fmt,negative);lemma_max_finite(fmt);lemma_magnitude_at_most_max(two);
    let max=scaled_magnitude(max_finite(fmt));let ulp=finite_max_ulp(fmt);
    assert(max>=2);assert(ulp>0);
    assert(!round_overflows(fmt,x));
    assert(round_distance(x,one)==1&&round_distance(x,two)==1);
    reveal(round_ties_even);
    assert forall |other:FloatBits| #![trigger round_distance(x,other)] float_format(other)==fmt&&finite(other)
        implies round_distance(x,two)<=round_distance(x,other)
            &&(round_distance(x,two)==round_distance(x,other)&&scaled_magnitude(two)!=scaled_magnitude(other)==>even_significand(two)) by {
        let o=scaled_magnitude(other);
        if o<=1{}else{assert(o>=2);}
    }
    assert(round_ties_even(fmt,x,two));
    if round_ties_even(fmt,x,one) {assert(even_significand(one));}
}

// Exact overflow boundary, just below and exactly at the midpoint.
pub proof fn lemma_overflow_midpoint(fmt:FloatFormat,negative:bool)
    ensures ({
        let max=scaled_magnitude(max_finite(fmt));let ulp=finite_max_ulp(fmt);
        let below=ExactMagnitude{negative,numerator:2*max+ulp-1,denominator:2};
        let tie=ExactMagnitude{negative,numerator:2*max+ulp,denominator:2};
        !round_overflows(fmt,below)&&round_overflows(fmt,tie)
        &&round_ties_even(fmt,tie,signed_infinity(fmt,negative))
        &&!round_ties_even(fmt,tie,max_finite(fmt))
    }),
{
    lemma_max_finite(fmt);lemma_scaled_magnitude_nonnegative(max_finite(fmt));
    let positive=float_from_raw(fmt,infinity_magnitude(fmt));
    match fmt{
        FloatFormat::F32=>{assert((0x7f80_0000u32&0x7fff_ffffu32)==0x7f80_0000u32)by(bit_vector);},
        FloatFormat::F64=>{assert((0x7ff0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x7ff0_0000_0000_0000u64)by(bit_vector);},
    }
    lemma_float_sign_ops(positive,positive);
    reveal(round_ties_even);
}

pub proof fn lemma_round_half_min_subnormal_rejects_odd(fmt:FloatFormat,negative:bool)
    ensures !round_ties_even(fmt,ExactMagnitude{negative,numerator:1,denominator:2},small_subnormal(fmt,1,negative)),
{
    let z=signed_zero(fmt,negative);let one=small_subnormal(fmt,1,negative);let x=ExactMagnitude{negative,numerator:1,denominator:2};
    lemma_round_half_min_subnormal(fmt,negative);lemma_signed_zero_order(fmt);lemma_scaled_magnitude_nonnegative(z);
    lemma_small_subnormal_examples(fmt,negative);
    reveal(round_ties_even);
    assert(round_distance(x,z)==1&&round_distance(x,one)==1);
    if round_ties_even(fmt,x,one){assert(even_significand(one));}
}

// Values above MAX but strictly below the midpoint must still round to MAX,
// not overflow merely because the exact value lies outside the finite range.
pub proof fn lemma_round_above_max_below_overflow(fmt:FloatFormat,x:ExactMagnitude)
    requires exact_well_formed(x),
        x.numerator>=scaled_magnitude(max_finite(fmt))*x.denominator,
        !round_overflows(fmt,x),
    ensures round_ties_even(fmt,x,if x.negative{float_neg(max_finite(fmt))}else{max_finite(fmt)}),
{
    let max=max_finite(fmt);let out=if x.negative{float_neg(max)}else{max};
    lemma_max_finite(fmt);lemma_float_sign_ops(max,max);
    assert(scaled_magnitude(out)==scaled_magnitude(max));
    let m=scaled_magnitude(max);let d=x.denominator;let n=x.numerator;
    assert(round_distance(x,out)==n-m*d);
    reveal(round_ties_even);
    assert forall |other:FloatBits| #![trigger round_distance(x,other)]
        float_format(other)==fmt&&finite(other)
        implies round_distance(x,out)<=round_distance(x,other)
           &&(round_distance(x,out)==round_distance(x,other)&&scaled_magnitude(out)!=scaled_magnitude(other)==>even_significand(out)) by {
        lemma_magnitude_at_most_max(other);
        let o=scaled_magnitude(other);
        assert(o*d<=m*d)by(nonlinear_arith) requires o<=m,d>0;
        assert(round_distance(x,other)==n-o*d);
        if o<m {assert(o*d<m*d)by(nonlinear_arith) requires o<m,d>0;}
    }
}

}
