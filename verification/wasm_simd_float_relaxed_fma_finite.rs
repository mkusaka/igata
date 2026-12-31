//! Independent restricted finite-input relaxed madd/nmadd mathematics.
//! Shared choice selects single exact fused rounding or two scalar rounded
//! operations; deterministic profile always uses the latter. NaN/Inf inputs
//! and actual process-wide selection or native/emitted implementation remain
//! out of scope. Finite operands may overflow to infinity in either rounding.
#[path="wasm_simd_float_unique.rs"]
pub mod wasm_simd_float_unique;
use vstd::prelude::*;
use wasm_simd_float_unique::*;
use wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::*;
use wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding_total::*;
use wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::*;
use wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub ghost enum RelaxedFmaOp{Madd,Nmadd}
pub open spec fn fma_lhs(op:RelaxedFmaOp,a:FloatBits)->FloatBits{if op==RelaxedFmaOp::Nmadd{float_neg(a)}else{a}}
pub open spec fn finite_fma_supported(a:FloatBits,b:FloatBits,c:FloatBits)->bool{
    float_format(a)==float_format(b)&&float_format(b)==float_format(c)&&finite(a)&&finite(b)&&finite(c)
}
pub open spec fn finite_fma_numerator(op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)->int{
    scaled_signed(fma_lhs(op,a))*scaled_signed(b)+scaled_signed(c)*two_power(min_subnormal_scale(float_format(a)))
}
pub open spec fn finite_fma_exact(op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)->ExactMagnitude{
    let n=finite_fma_numerator(op,a,b,c);let x=fma_lhs(op,a);
    ExactMagnitude{negative:n<0||(n==0&&(float_sign(x)!=float_sign(b))&&float_sign(c)),numerator:int_abs(n),denominator:two_power(min_subnormal_scale(float_format(a)))}
}
pub open spec fn finite_fused_fma(op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)->FloatBits{
    rounded_rational(float_format(a),finite_fma_exact(op,a,b,c))
}
pub proof fn lemma_finite_fused_fma(op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)
    requires finite_fma_supported(a,b,c),
    ensures exact_well_formed(finite_fma_exact(op,a,b,c)),
        round_ties_even(float_format(a),finite_fma_exact(op,a,b,c),finite_fused_fma(op,a,b,c)),
        float_format(finite_fused_fma(op,a,b,c))==float_format(a),!float_nan(finite_fused_fma(op,a,b,c)),
        forall |out:FloatBits| #[trigger] round_ties_even(float_format(a),finite_fma_exact(op,a,b,c),out)==>out==finite_fused_fma(op,a,b,c),
{
    lemma_two_power_positive(min_subnormal_scale(float_format(a)));
    lemma_round_rational_total_unique(float_format(a),finite_fma_exact(op,a,b,c));
    lemma_signed_infinity_format(float_format(a),finite_fma_exact(op,a,b,c).negative);reveal(round_ties_even);
}
pub open spec fn finite_unfused_fma(op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)->FloatBits{
    arithmetic_witness(FloatArithmetic::Add,arithmetic_witness(FloatArithmetic::Mul,fma_lhs(op,a),b),c)
}
pub open spec fn finite_unfused_allowed(profile:FloatProfile,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits,out:FloatBits)->bool{
    exists |mid:FloatBits| #[trigger] arithmetic_result_allowed(profile,FloatArithmetic::Mul,fma_lhs(op,a),b,mid)&&
        arithmetic_result_allowed(profile,FloatArithmetic::Add,mid,c,out)
}
pub proof fn lemma_finite_unfused_fma(profile:FloatProfile,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)
    requires finite_fma_supported(a,b,c),
    ensures finite_unfused_allowed(profile,op,a,b,c,finite_unfused_fma(op,a,b,c)),
        float_format(finite_unfused_fma(op,a,b,c))==float_format(a),!float_nan(finite_unfused_fma(op,a,b,c)),
        forall |out:FloatBits| #[trigger] finite_unfused_allowed(profile,op,a,b,c,out)==>out==finite_unfused_fma(op,a,b,c),
{
    let x=fma_lhs(op,a);lemma_float_sign_ops(a,a);lemma_neg_scaled(a);
    let fmt=float_format(a);let mid=arithmetic_witness(FloatArithmetic::Mul,x,b);let out=finite_unfused_fma(op,a,b,c);
    lemma_arithmetic_total(profile,FloatArithmetic::Mul,x,b);
    lemma_exact_binary_well_formed(FloatArithmetic::Mul,x,b);lemma_round_rational_total_unique(fmt,exact_finite_binary(FloatArithmetic::Mul,x,b).unwrap());
    lemma_signed_infinity_format(fmt,float_sign(x)!=float_sign(b));reveal(round_ties_even);
    assert(!float_nan(mid)&&float_format(mid)==fmt);
    lemma_arithmetic_total(profile,FloatArithmetic::Add,mid,c);reveal(arithmetic_result_allowed);
    if float_inf(mid){assert(out==mid);}
    else{
        assert(finite(mid));
        lemma_exact_binary_well_formed(FloatArithmetic::Add,mid,c);
        let sum=exact_finite_binary(FloatArithmetic::Add,mid,c).unwrap();
        lemma_round_rational_total_unique(fmt,sum);lemma_signed_infinity_format(fmt,sum.negative);
        assert(out==rounded_rational(fmt,sum));reveal(round_ties_even);
    }
    assert(!float_nan(out)&&float_format(out)==fmt);
    assert(finite_unfused_allowed(profile,op,a,b,c,out)) by{
        assert(arithmetic_result_allowed(profile,FloatArithmetic::Mul,x,b,mid)&&arithmetic_result_allowed(profile,FloatArithmetic::Add,mid,c,out));
    }
    assert forall |o:FloatBits| #[trigger] finite_unfused_allowed(profile,op,a,b,c,o) implies o==out by{
        let m=choose |m:FloatBits| arithmetic_result_allowed(profile,FloatArithmetic::Mul,x,b,m)&&arithmetic_result_allowed(profile,FloatArithmetic::Add,m,c,o);
        assert(m==mid);
    }
}
pub open spec fn effective_fma_fused(profile:FloatProfile,fused:bool)->bool{profile!=FloatProfile::Deterministic&&fused}
pub open spec fn finite_relaxed_fma(profile:FloatProfile,fused:bool,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)->FloatBits{
    if effective_fma_fused(profile,fused){finite_fused_fma(op,a,b,c)}else{finite_unfused_fma(op,a,b,c)}
}
pub open spec fn finite_relaxed_fma_allowed(profile:FloatProfile,fused:bool,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits,out:FloatBits)->bool{
    finite_fma_supported(a,b,c)&&if effective_fma_fused(profile,fused){round_ties_even(float_format(a),finite_fma_exact(op,a,b,c),out)}
    else{finite_unfused_allowed(profile,op,a,b,c,out)}
}
pub proof fn lemma_finite_relaxed_fma(profile:FloatProfile,fused:bool,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)
    requires finite_fma_supported(a,b,c),
    ensures finite_relaxed_fma_allowed(profile,fused,op,a,b,c,finite_relaxed_fma(profile,fused,op,a,b,c)),
        float_format(finite_relaxed_fma(profile,fused,op,a,b,c))==float_format(a),!float_nan(finite_relaxed_fma(profile,fused,op,a,b,c)),
        forall |out:FloatBits| #[trigger] finite_relaxed_fma_allowed(profile,fused,op,a,b,c,out)==>out==finite_relaxed_fma(profile,fused,op,a,b,c),
{
    if effective_fma_fused(profile,fused){lemma_finite_fused_fma(op,a,b,c);}
    else{lemma_finite_unfused_fma(profile,op,a,b,c);}
}
pub open spec fn vec_finite_relaxed_fma_supported(fmt:FloatFormat,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(b)&&float_vec_valid(c)&&forall |i:nat|(i+1)*float_width(fmt)<=16==>
        #[trigger] finite_fma_supported(float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i))
}
pub open spec fn vec_finite_relaxed_fma(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)->Seq<u8>{
    pack_float_values(fmt,|i:nat|finite_relaxed_fma(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i)))
}
pub open spec fn vec_finite_relaxed_fma_allowed(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,out:Seq<u8>)->bool{
    vec_finite_relaxed_fma_supported(fmt,a,b,c)&&float_vec_valid(out)&&forall |i:nat|(i+1)*float_width(fmt)<=16==>
        #[trigger] finite_relaxed_fma_allowed(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i),float_lane(out,fmt,i))
}
pub proof fn lemma_vec_finite_relaxed_fma_lane(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,i:nat)
    requires vec_finite_relaxed_fma_supported(fmt,a,b,c),(i+1)*float_width(fmt)<=16,
    ensures float_vec_valid(vec_finite_relaxed_fma(profile,fused,fmt,op,a,b,c)),
        float_lane(vec_finite_relaxed_fma(profile,fused,fmt,op,a,b,c),fmt,i)==finite_relaxed_fma(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i)),
        finite_relaxed_fma_allowed(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i),float_lane(vec_finite_relaxed_fma(profile,fused,fmt,op,a,b,c),fmt,i)),
{
    assert(finite_fma_supported(float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i)));
    lemma_finite_relaxed_fma(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i));
    lemma_pack_float_value(fmt,|j:nat|finite_relaxed_fma(profile,fused,op,float_lane(a,fmt,j),float_lane(b,fmt,j),float_lane(c,fmt,j)),i);
}
pub proof fn lemma_vec_finite_relaxed_fma_total(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires vec_finite_relaxed_fma_supported(fmt,a,b,c),
    ensures vec_finite_relaxed_fma_allowed(profile,fused,fmt,op,a,b,c,vec_finite_relaxed_fma(profile,fused,fmt,op,a,b,c)),
{
    let z=vec_finite_relaxed_fma(profile,fused,fmt,op,a,b,c);lemma_vec_finite_relaxed_fma_lane(profile,fused,fmt,op,a,b,c,0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
        #[trigger] finite_relaxed_fma_allowed(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i),float_lane(z,fmt,i)) by{
        lemma_vec_finite_relaxed_fma_lane(profile,fused,fmt,op,a,b,c,i);
    }
}
pub proof fn lemma_vec_finite_relaxed_fma_unique(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,out:Seq<u8>)
    requires vec_finite_relaxed_fma_allowed(profile,fused,fmt,op,a,b,c,out),
    ensures out==vec_finite_relaxed_fma(profile,fused,fmt,op,a,b,c),
{
    let z=vec_finite_relaxed_fma(profile,fused,fmt,op,a,b,c);lemma_vec_finite_relaxed_fma_total(profile,fused,fmt,op,a,b,c);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(out,fmt,i)==#[trigger] float_lane(z,fmt,i) by{
        let x=float_lane(a,fmt,i);let y=float_lane(b,fmt,i);let t=float_lane(c,fmt,i);let o=float_lane(out,fmt,i);
        assert(finite_relaxed_fma_allowed(profile,fused,op,x,y,t,o));
        lemma_finite_relaxed_fma(profile,fused,op,x,y,t);lemma_vec_finite_relaxed_fma_lane(profile,fused,fmt,op,a,b,c,i);
    }
    lemma_float_lane_extensionality(out,z,fmt);
}
pub proof fn lemma_vec_finite_fma_deterministic_ignores_choice(fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires vec_finite_relaxed_fma_supported(fmt,a,b,c),
    ensures vec_finite_relaxed_fma(FloatProfile::Deterministic,true,fmt,op,a,b,c)==vec_finite_relaxed_fma(FloatProfile::Deterministic,false,fmt,op,a,b,c),
{
    let p=FloatProfile::Deterministic;let x=vec_finite_relaxed_fma(p,true,fmt,op,a,b,c);let y=vec_finite_relaxed_fma(p,false,fmt,op,a,b,c);
    lemma_vec_finite_relaxed_fma_lane(p,true,fmt,op,a,b,c,0);lemma_vec_finite_relaxed_fma_lane(p,false,fmt,op,a,b,c,0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(x,fmt,i)==#[trigger] float_lane(y,fmt,i) by{
        lemma_vec_finite_relaxed_fma_lane(p,true,fmt,op,a,b,c,i);lemma_vec_finite_relaxed_fma_lane(p,false,fmt,op,a,b,c,i);
    }
    lemma_float_lane_extensionality(x,y,fmt);
}
}
