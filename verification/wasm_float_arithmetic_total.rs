//! Pure IEEE source arithmetic relation for add/sub/mul/div. Exact rational
//! intermediate magnitudes use the same minimum-subnormal unit as the
//! independently verified interpretation. NaN/inf/zero behavior is explicit.
#[path="wasm_float_rounding_total.rs"]
pub mod wasm_float_rounding_total;
pub use wasm_float_rounding_total::wasm_float_rounding;
use wasm_float_rounding_total::*;
use vstd::prelude::*;
use wasm_float_rounding::*;
use wasm_float_rounding::wasm_float_numeric::*;
use wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;

verus! {

pub ghost enum FloatArithmetic {Add,Sub,Mul,Div}
pub open spec fn effective_rhs(op:FloatArithmetic,b:FloatBits)->FloatBits {
    if op==FloatArithmetic::Sub{float_neg(b)}else{b}
}

pub open spec fn exact_finite_binary(op:FloatArithmetic,a:FloatBits,b:FloatBits)->Option<ExactMagnitude> {
    if float_format(a)!=float_format(b)||!finite(a)||!finite(b){None}
    else{
        let fmt=float_format(a);
        let ma=scaled_magnitude(a);let mb=scaled_magnitude(b);
        let negative=float_sign(a)!=float_sign(b);
        let unit=two_power(min_subnormal_scale(fmt));
        match op {
            FloatArithmetic::Add|FloatArithmetic::Sub=>{
                let rhs=effective_rhs(op,b);let n=scaled_signed(a)+scaled_signed(rhs);
                Some(ExactMagnitude{negative:n<0||(n==0&&float_sign(a)&&float_sign(rhs)),numerator:int_abs(n),denominator:1})
            },
            FloatArithmetic::Mul=>Some(ExactMagnitude{negative,numerator:ma*mb,denominator:unit}),
            FloatArithmetic::Div=>if float_zero(b){None}else{Some(ExactMagnitude{negative,numerator:ma*unit,denominator:mb})},
        }
    }
}

pub open spec fn arithmetic_nan_case(op:FloatArithmetic,a:FloatBits,b:FloatBits)->bool {
    if float_nan(a)||float_nan(b){true}else{
        match op{
            FloatArithmetic::Add|FloatArithmetic::Sub=>{
                let rhs=effective_rhs(op,b);
                float_inf(a)&&float_inf(rhs)&&float_sign(a)!=float_sign(rhs)
            },
            FloatArithmetic::Mul=>(float_inf(a)&&float_zero(b))||(float_zero(a)&&float_inf(b)),
            FloatArithmetic::Div=>(float_inf(a)&&float_inf(b))||(float_zero(a)&&float_zero(b)),
        }
    }
}

#[verifier::opaque]
pub open spec fn arithmetic_result_allowed(profile:FloatProfile,op:FloatArithmetic,a:FloatBits,b:FloatBits,out:FloatBits)->bool {
    if float_format(a)!=float_format(b)||float_format(a)!=float_format(out){false}
    else if arithmetic_nan_case(op,a,b){nan_result_allowed(profile,a,b,out)}
    else {
        let fmt=float_format(a);let negative=float_sign(a)!=float_sign(b);
        match op{
            FloatArithmetic::Add|FloatArithmetic::Sub=>{
                let rhs=effective_rhs(op,b);
                if float_inf(a){out==a}
                else if float_inf(rhs){out==rhs}
                else{match exact_finite_binary(op,a,b){Some(x)=>round_ties_even(fmt,x,out),None=>false}}
            },
            FloatArithmetic::Mul=>{
                if float_inf(a)||float_inf(b){out==signed_infinity(fmt,negative)}
                else{match exact_finite_binary(op,a,b){Some(x)=>round_ties_even(fmt,x,out),None=>false}}
            },
            FloatArithmetic::Div=>{
                if float_inf(a)||float_zero(b){out==signed_infinity(fmt,negative)}
                else if float_inf(b)||float_zero(a){out==signed_zero(fmt,negative)}
                else{match exact_finite_binary(op,a,b){Some(x)=>round_ties_even(fmt,x,out),None=>false}}
            },
        }
    }
}

#[verifier::opaque]
pub open spec fn rounded_arithmetic_step(s:FloatFrame,fmt:FloatFormat,op:FloatArithmetic,profile:FloatProfile,out:FloatBits)->FloatTransition {
    let n=s.stack.len();
    if n<2{FloatTransition::Invalid}else{
        match (s.stack[(n-2) as int],s.stack[(n-1) as int]){
            (FloatOperand::Float(a),FloatOperand::Float(b))=>
                if float_format(a)!=fmt||float_format(b)!=fmt{FloatTransition::Invalid}
                else if !arithmetic_result_allowed(profile,op,a,b,out){FloatTransition::RejectedChoice}
                else{FloatTransition::Next(advance_float(s,s.stack.subrange(0,(n-2) as int).push(FloatOperand::Float(out))))},
            _=>FloatTransition::Invalid,
        }
    }
}

pub proof fn lemma_neg_scaled(v:FloatBits)
    ensures scaled_magnitude(float_neg(v))==scaled_magnitude(v),scaled_signed(float_neg(v))==-scaled_signed(v),
        finite(float_neg(v))==finite(v),float_inf(float_neg(v))==float_inf(v),float_zero(float_neg(v))==float_zero(v),
{
    lemma_float_sign_ops(v,v);
}

pub proof fn lemma_exact_binary_well_formed(op:FloatArithmetic,a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),finite(a),finite(b),op!=FloatArithmetic::Div||!float_zero(b),
    ensures exact_finite_binary(op,a,b).is_some(),exact_well_formed(exact_finite_binary(op,a,b).unwrap()),
{
    lemma_scaled_magnitude_nonnegative(a);lemma_scaled_magnitude_nonnegative(b);
    let scale=two_power(min_subnormal_scale(float_format(a)));lemma_two_power_positive(min_subnormal_scale(float_format(a)));
    let ma=scaled_magnitude(a);let mb=scaled_magnitude(b);
    assert(ma*mb>=0)by(nonlinear_arith)requires ma>=0,mb>=0;
    assert(ma*scale>=0)by(nonlinear_arith)requires ma>=0,scale>0;
}

pub proof fn lemma_arithmetic_nan(profile:FloatProfile,op:FloatArithmetic,a:FloatBits,b:FloatBits,out:FloatBits)
    requires float_format(a)==float_format(b),arithmetic_nan_case(op,a,b),
    ensures arithmetic_result_allowed(profile,op,a,b,out)==nan_result_allowed(profile,a,b,out),
        arithmetic_result_allowed(profile,op,a,b,positive_canonical_nan(float_format(a))),
        arithmetic_result_allowed(profile,op,a,b,out)==>float_nan(out)&&arithmetic_nan(out),
{
    lemma_nan_result_profile(profile,a,b,out);
    reveal(arithmetic_result_allowed);
}

pub proof fn lemma_add_zero(profile:FloatProfile,a:FloatBits,negative_zero:bool)
    requires finite(a),
    ensures ({
        let fmt=float_format(a);let z=signed_zero(fmt,negative_zero);
        let out=if float_zero(a){signed_zero(fmt,float_sign(a)&&negative_zero)}else{a};
        arithmetic_result_allowed(profile,FloatArithmetic::Add,a,z,out)
        &&(forall |candidate:FloatBits| #[trigger] arithmetic_result_allowed(profile,FloatArithmetic::Add,a,z,candidate)==>candidate==out)
    }),
{
    let fmt=float_format(a);let z=signed_zero(fmt,negative_zero);
    lemma_signed_zero_order(fmt);lemma_scaled_magnitude_nonnegative(z);lemma_scaled_magnitude_nonnegative(a);
    if float_zero(a) {
        let sign=float_sign(a)&&negative_zero;
        lemma_round_signed_zero(fmt,sign,1);
    }else{
        let m=scaled_magnitude(a);
        assert(m>0);
        let x=exact_finite_binary(FloatArithmetic::Add,a,z).unwrap();
        assert(x==ExactMagnitude{negative:float_sign(a),numerator:m,denominator:1});
        lemma_round_exact_value(a,1);
    }
    reveal(arithmetic_result_allowed);
}

pub proof fn lemma_sub_self(profile:FloatProfile,a:FloatBits)
    requires finite(a),
    ensures arithmetic_result_allowed(profile,FloatArithmetic::Sub,a,a,signed_zero(float_format(a),false)),
        forall |out:FloatBits| #[trigger] arithmetic_result_allowed(profile,FloatArithmetic::Sub,a,a,out)==>out==signed_zero(float_format(a),false),
{
    lemma_neg_scaled(a);lemma_float_sign_ops(a,a);
    lemma_round_signed_zero(float_format(a),false,1);
    reveal(arithmetic_result_allowed);
}

pub proof fn lemma_mul_finite_zero(profile:FloatProfile,a:FloatBits,negative_zero:bool)
    requires finite(a),
    ensures ({
        let fmt=float_format(a);let z=signed_zero(fmt,negative_zero);let out=signed_zero(fmt,float_sign(a)!=negative_zero);
        arithmetic_result_allowed(profile,FloatArithmetic::Mul,a,z,out)
        &&(forall |candidate:FloatBits| #[trigger] arithmetic_result_allowed(profile,FloatArithmetic::Mul,a,z,candidate)==>candidate==out)
    }),
{
    let fmt=float_format(a);let z=signed_zero(fmt,negative_zero);
    lemma_signed_zero_order(fmt);lemma_scaled_magnitude_nonnegative(z);
    assert(float_format(z)==fmt&&finite(z)&&float_sign(z)==negative_zero);
    let ma=scaled_magnitude(a);let mb=scaled_magnitude(z);
    assert(mb==0);
    assert(ma*mb==0)by(nonlinear_arith)requires mb==0;
    let d=two_power(min_subnormal_scale(fmt));
    let sign=float_sign(a)!=negative_zero;
    let x=ExactMagnitude{negative:sign,numerator:0,denominator:d};
    assert(exact_finite_binary(FloatArithmetic::Mul,a,z)==Some(x));
    lemma_two_power_positive(min_subnormal_scale(fmt));
    lemma_round_signed_zero(fmt,sign,d);
    reveal(arithmetic_result_allowed);
    assert forall |out:FloatBits| #[trigger] arithmetic_result_allowed(profile,FloatArithmetic::Mul,a,z,out)
        implies out==signed_zero(fmt,sign) by { assert(round_ties_even(fmt,x,out)); }
}

pub proof fn lemma_round_arithmetic_step(s:FloatFrame,fmt:FloatFormat,op:FloatArithmetic,profile:FloatProfile,a:FloatBits,b:FloatBits,out:FloatBits)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==FloatOperand::Float(a),s.stack.last()==FloatOperand::Float(b),
        float_format(a)==fmt,float_format(b)==fmt,
    ensures rounded_arithmetic_step(s,fmt,op,profile,out)==
        if arithmetic_result_allowed(profile,op,a,b,out) {
            FloatTransition::Next(advance_float(s,s.stack.subrange(0,(s.stack.len()-2) as int).push(FloatOperand::Float(out))))
        }else{FloatTransition::RejectedChoice},
{
    reveal(rounded_arithmetic_step);
}

pub proof fn lemma_div_special_non_nan(profile:FloatProfile,a:FloatBits,b:FloatBits,out:FloatBits)
    requires float_format(a)==float_format(b),float_format(out)==float_format(a),!arithmetic_nan_case(FloatArithmetic::Div,a,b),
    ensures (float_inf(a)||float_zero(b))==>arithmetic_result_allowed(profile,FloatArithmetic::Div,a,b,out)==(out==signed_infinity(float_format(a),float_sign(a)!=float_sign(b))),
        (!float_inf(a)&&!float_zero(b)&&(float_inf(b)||float_zero(a)))==>arithmetic_result_allowed(profile,FloatArithmetic::Div,a,b,out)==(out==signed_zero(float_format(a),float_sign(a)!=float_sign(b))),
{
    reveal(arithmetic_result_allowed);
}


// === New composition: totality of the exact arithmetic result relation ===
// Witness selection uses the separately proved total rational nearest-even
// function for every finite arithmetic case.
pub open spec fn arithmetic_witness(op:FloatArithmetic,a:FloatBits,b:FloatBits)->FloatBits {
    let fmt=float_format(a);
    if arithmetic_nan_case(op,a,b){positive_canonical_nan(fmt)}else{
        let neg=float_sign(a)!=float_sign(b);
        match op{
            FloatArithmetic::Add|FloatArithmetic::Sub=>{
                let rhs=effective_rhs(op,b);
                if float_inf(a){a}else if float_inf(rhs){rhs}
                else{rounded_rational(fmt,exact_finite_binary(op,a,b).unwrap())}
            },
            FloatArithmetic::Mul=>{
                if float_inf(a)||float_inf(b){signed_infinity(fmt,neg)}
                else{rounded_rational(fmt,exact_finite_binary(op,a,b).unwrap())}
            },
            FloatArithmetic::Div=>{
                if float_inf(a)||float_zero(b){signed_infinity(fmt,neg)}
                else if float_inf(b)||float_zero(a){signed_zero(fmt,neg)}
                else{rounded_rational(fmt,exact_finite_binary(op,a,b).unwrap())}
            },
        }
    }
}
pub proof fn lemma_signed_infinity_format(fmt:FloatFormat,neg:bool)
    ensures float_format(signed_infinity(fmt,neg))==fmt,float_inf(signed_infinity(fmt,neg)),float_sign(signed_infinity(fmt,neg))==neg,
{
    let p=float_from_raw(fmt,infinity_magnitude(fmt));
    match fmt{
        FloatFormat::F32=>{assert((0x7f80_0000u32&0x7fff_ffffu32)==0x7f80_0000u32&&(0x7f80_0000u32&0x8000_0000u32)==0)by(bit_vector);},
        FloatFormat::F64=>{assert((0x7ff0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x7ff0_0000_0000_0000u64&&(0x7ff0_0000_0000_0000u64&0x8000_0000_0000_0000u64)==0)by(bit_vector);},
    }
    lemma_float_sign_ops(p,p);
}
pub proof fn lemma_arithmetic_total(profile:FloatProfile,op:FloatArithmetic,a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),
    ensures arithmetic_result_allowed(profile,op,a,b,arithmetic_witness(op,a,b)),
        forall |out:FloatBits| #[trigger] arithmetic_result_allowed(profile,op,a,b,out)
            &&(!arithmetic_nan_case(op,a,b)||profile==FloatProfile::Deterministic)
                ==>out==arithmetic_witness(op,a,b),
{
    let fmt=float_format(a);let neg=float_sign(a)!=float_sign(b);let res=arithmetic_witness(op,a,b);
    if arithmetic_nan_case(op,a,b){
        lemma_arithmetic_nan(profile,op,a,b,res);
        reveal(arithmetic_result_allowed);
    }else{
        assert(!float_nan(a)&&!float_nan(b));
        lemma_signed_infinity_format(fmt,neg);lemma_signed_zero_order(fmt);
        if op==FloatArithmetic::Add||op==FloatArithmetic::Sub{
            let rhs=effective_rhs(op,b);
            lemma_neg_scaled(b);lemma_float_sign_ops(b,b);
            if !float_inf(a)&&!float_inf(rhs){
                assert(finite(a)&&finite(b));
                lemma_exact_binary_well_formed(op,a,b);
                lemma_round_rational_total_unique(fmt,exact_finite_binary(op,a,b).unwrap());
                reveal(round_ties_even);
            }
        }else if op==FloatArithmetic::Mul{
            if !float_inf(a)&&!float_inf(b){
                lemma_exact_binary_well_formed(op,a,b);
                lemma_round_rational_total_unique(fmt,exact_finite_binary(op,a,b).unwrap());
                reveal(round_ties_even);
            }
        }else{
            if !float_inf(a)&&!float_zero(b)&&!float_inf(b)&&!float_zero(a){
                lemma_exact_binary_well_formed(op,a,b);
                lemma_round_rational_total_unique(fmt,exact_finite_binary(op,a,b).unwrap());
                reveal(round_ties_even);
            }
        }
        reveal(arithmetic_result_allowed);
    }
}

}
