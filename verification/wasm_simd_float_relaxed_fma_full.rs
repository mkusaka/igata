//! Independent IEEE/Wasm relaxed multiply-add source relation, extends the
//! finite model with same-format NaN/Inf branches and retains nondeterminism
//! in ordinary NaN results. Fixed FMA selector is mathematical input only.
#[path="wasm_simd_float_relaxed_fma_finite.rs"]
pub mod wasm_simd_float_relaxed_fma_finite;
use vstd::prelude::*;
use wasm_simd_float_relaxed_fma_finite::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub open spec fn fma_formats_match(a:FloatBits,b:FloatBits,c:FloatBits)->bool{float_format(a)==float_format(b)&&float_format(b)==float_format(c)}
pub open spec fn fma_nan_result_allowed(profile:FloatProfile,a:FloatBits,b:FloatBits,c:FloatBits,out:FloatBits)->bool{
    fma_formats_match(a,b,c)&&float_format(out)==float_format(a)&&
    if profile==FloatProfile::Deterministic{out==positive_canonical_nan(float_format(a))}
    else if (!float_nan(a)||canonical_nan(a))&&(!float_nan(b)||canonical_nan(b))&&(!float_nan(c)||canonical_nan(c)){canonical_nan(out)}else{arithmetic_nan(out)}
}
pub proof fn lemma_fma_nan_relation(profile:FloatProfile,a:FloatBits,b:FloatBits,c:FloatBits,out:FloatBits)
    requires fma_formats_match(a,b,c),
    ensures fma_nan_result_allowed(profile,a,b,c,positive_canonical_nan(float_format(a))),
        fma_nan_result_allowed(profile,a,b,c,out)==>float_nan(out)&&arithmetic_nan(out),
        fma_nan_result_allowed(profile,a,b,c,out)&&profile==FloatProfile::Deterministic==>out==positive_canonical_nan(float_format(a)),
{
    lemma_nan_result_profile(profile,a,b,out);lemma_nan_result_profile(profile,a,c,out);
    let fmt=float_format(a);
    match fmt{
        FloatFormat::F32=>{assert(0x7fc0_0000u32&0x7fff_ffffu32==0x7fc0_0000u32)by(bit_vector);},
        FloatFormat::F64=>{assert(0x7ff8_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64==0x7ff8_0000_0000_0000u64)by(bit_vector);},
    }
}
pub open spec fn fused_fma_nan_case(op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)->bool{
    let x=fma_lhs(op,a);let prod_negative=float_sign(x)!=float_sign(b);
    float_nan(x)||float_nan(b)||float_nan(c)||float_inf(x)&&float_zero(b)||float_zero(x)&&float_inf(b)||
        (float_inf(x)||float_inf(b))&&float_inf(c)&&prod_negative!=float_sign(c)
}
pub open spec fn full_fused_fma(op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)->FloatBits{
    let x=fma_lhs(op,a);let fmt=float_format(a);
    if fused_fma_nan_case(op,a,b,c){positive_canonical_nan(fmt)}
    else if float_inf(x)||float_inf(b){signed_infinity(fmt,float_sign(x)!=float_sign(b))}
    else if float_inf(c){c}else{finite_fused_fma(op,a,b,c)}
}
pub open spec fn full_fused_fma_allowed(profile:FloatProfile,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits,out:FloatBits)->bool{
    fma_formats_match(a,b,c)&&float_format(out)==float_format(a)&&{
        let x=fma_lhs(op,a);let fmt=float_format(a);
        if fused_fma_nan_case(op,a,b,c){fma_nan_result_allowed(profile,x,b,c,out)}
        else if float_inf(x)||float_inf(b){out==signed_infinity(fmt,float_sign(x)!=float_sign(b))}
        else if float_inf(c){out==c}else{round_ties_even(fmt,finite_fma_exact(op,a,b,c),out)}
    }
}
pub proof fn lemma_full_fused_fma(profile:FloatProfile,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)
    requires fma_formats_match(a,b,c),
    ensures full_fused_fma_allowed(profile,op,a,b,c,full_fused_fma(op,a,b,c)),
        float_format(full_fused_fma(op,a,b,c))==float_format(a),
        forall |out:FloatBits| #[trigger] full_fused_fma_allowed(profile,op,a,b,c,out)&&
            (profile==FloatProfile::Deterministic||!fused_fma_nan_case(op,a,b,c))==>out==full_fused_fma(op,a,b,c),
{
    let x=fma_lhs(op,a);let fmt=float_format(a);let w=full_fused_fma(op,a,b,c);
    lemma_float_sign_ops(a,a);lemma_neg_scaled(a);
    if fused_fma_nan_case(op,a,b,c){lemma_fma_nan_relation(profile,x,b,c,w);}
    else if float_inf(x)||float_inf(b){lemma_signed_infinity_format(fmt,float_sign(x)!=float_sign(b));}
    else if !float_inf(c){assert(finite_fma_supported(a,b,c));lemma_finite_fused_fma(op,a,b,c);}
}
pub open spec fn full_unfused_non_nan(op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)->bool{
    let x=fma_lhs(op,a);let mid=arithmetic_witness(FloatArithmetic::Mul,x,b);
    !arithmetic_nan_case(FloatArithmetic::Mul,x,b)&&!arithmetic_nan_case(FloatArithmetic::Add,mid,c)
}
pub proof fn lemma_full_unfused_fma(profile:FloatProfile,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)
    requires fma_formats_match(a,b,c),
    ensures finite_unfused_allowed(profile,op,a,b,c,finite_unfused_fma(op,a,b,c)),
        float_format(finite_unfused_fma(op,a,b,c))==float_format(a),
        forall |out:FloatBits| #[trigger] finite_unfused_allowed(profile,op,a,b,c,out)&&
            (profile==FloatProfile::Deterministic||full_unfused_non_nan(op,a,b,c))==>out==finite_unfused_fma(op,a,b,c),
{
    let x=fma_lhs(op,a);let mid=arithmetic_witness(FloatArithmetic::Mul,x,b);let w=finite_unfused_fma(op,a,b,c);
    lemma_float_sign_ops(a,a);lemma_arithmetic_total(profile,FloatArithmetic::Mul,x,b);reveal(arithmetic_result_allowed);
    assert(float_format(mid)==float_format(c));lemma_arithmetic_total(profile,FloatArithmetic::Add,mid,c);reveal(arithmetic_result_allowed);
    assert(finite_unfused_allowed(profile,op,a,b,c,w))by{
        assert(arithmetic_result_allowed(profile,FloatArithmetic::Mul,x,b,mid)&&arithmetic_result_allowed(profile,FloatArithmetic::Add,mid,c,w));
    }
    assert forall |out:FloatBits| #[trigger] finite_unfused_allowed(profile,op,a,b,c,out)&&
        (profile==FloatProfile::Deterministic||full_unfused_non_nan(op,a,b,c)) implies out==w by{
        let m=choose |m:FloatBits| arithmetic_result_allowed(profile,FloatArithmetic::Mul,x,b,m)&&arithmetic_result_allowed(profile,FloatArithmetic::Add,m,c,out);
        assert(m==mid);
    }
}
pub open spec fn full_relaxed_fma(profile:FloatProfile,fused:bool,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)->FloatBits{
    if effective_fma_fused(profile,fused){full_fused_fma(op,a,b,c)}else{finite_unfused_fma(op,a,b,c)}
}
pub open spec fn full_relaxed_fma_allowed(profile:FloatProfile,fused:bool,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits,out:FloatBits)->bool{
    fma_formats_match(a,b,c)&&if effective_fma_fused(profile,fused){full_fused_fma_allowed(profile,op,a,b,c,out)}else{finite_unfused_allowed(profile,op,a,b,c,out)}
}
pub open spec fn full_relaxed_fma_unique_cut(profile:FloatProfile,fused:bool,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)->bool{
    profile==FloatProfile::Deterministic||if effective_fma_fused(profile,fused){!fused_fma_nan_case(op,a,b,c)}else{full_unfused_non_nan(op,a,b,c)}
}
pub proof fn lemma_full_relaxed_fma(profile:FloatProfile,fused:bool,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)
    requires fma_formats_match(a,b,c),
    ensures full_relaxed_fma_allowed(profile,fused,op,a,b,c,full_relaxed_fma(profile,fused,op,a,b,c)),
        float_format(full_relaxed_fma(profile,fused,op,a,b,c))==float_format(a),
        forall |out:FloatBits| #[trigger] full_relaxed_fma_allowed(profile,fused,op,a,b,c,out)&&
            full_relaxed_fma_unique_cut(profile,fused,op,a,b,c)==>out==full_relaxed_fma(profile,fused,op,a,b,c),
{
    if effective_fma_fused(profile,fused){lemma_full_fused_fma(profile,op,a,b,c);}
    else{lemma_full_unfused_fma(profile,op,a,b,c);}
}
pub open spec fn vec_full_relaxed_fma(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)->Seq<u8>{
    pack_float_values(fmt,|i:nat|full_relaxed_fma(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i)))
}
pub open spec fn vec_full_relaxed_fma_allowed(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,out:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(b)&&float_vec_valid(c)&&float_vec_valid(out)&&forall |i:nat|(i+1)*float_width(fmt)<=16==>
        #[trigger] full_relaxed_fma_allowed(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i),float_lane(out,fmt,i))
}
pub proof fn lemma_vec_full_relaxed_fma_lane(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),float_lane_valid(b,fmt,i),float_lane_valid(c,fmt,i),
    ensures float_vec_valid(vec_full_relaxed_fma(profile,fused,fmt,op,a,b,c)),
        float_lane(vec_full_relaxed_fma(profile,fused,fmt,op,a,b,c),fmt,i)==full_relaxed_fma(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i)),
        full_relaxed_fma_allowed(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i),float_lane(vec_full_relaxed_fma(profile,fused,fmt,op,a,b,c),fmt,i)),
{
    lemma_full_relaxed_fma(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i));
    lemma_pack_float_value(fmt,|j:nat|full_relaxed_fma(profile,fused,op,float_lane(a,fmt,j),float_lane(b,fmt,j),float_lane(c,fmt,j)),i);
}
pub proof fn lemma_vec_full_relaxed_fma_total(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),float_vec_valid(c),
    ensures vec_full_relaxed_fma_allowed(profile,fused,fmt,op,a,b,c,vec_full_relaxed_fma(profile,fused,fmt,op,a,b,c)),
{
    let z=vec_full_relaxed_fma(profile,fused,fmt,op,a,b,c);lemma_vec_full_relaxed_fma_lane(profile,fused,fmt,op,a,b,c,0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
        #[trigger] full_relaxed_fma_allowed(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i),float_lane(z,fmt,i)) by{
        lemma_vec_full_relaxed_fma_lane(profile,fused,fmt,op,a,b,c,i);
    }
}
pub proof fn lemma_vec_full_relaxed_fma_unique(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,out:Seq<u8>)
    requires vec_full_relaxed_fma_allowed(profile,fused,fmt,op,a,b,c,out),
        forall |i:nat|(i+1)*float_width(fmt)<=16==>#[trigger] full_relaxed_fma_unique_cut(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i)),
    ensures out==vec_full_relaxed_fma(profile,fused,fmt,op,a,b,c),
{
    let z=vec_full_relaxed_fma(profile,fused,fmt,op,a,b,c);lemma_vec_full_relaxed_fma_total(profile,fused,fmt,op,a,b,c);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(out,fmt,i)==#[trigger] float_lane(z,fmt,i) by{
        let x=float_lane(a,fmt,i);let y=float_lane(b,fmt,i);let t=float_lane(c,fmt,i);let o=float_lane(out,fmt,i);
        assert(full_relaxed_fma_allowed(profile,fused,op,x,y,t,o));assert(full_relaxed_fma_unique_cut(profile,fused,op,x,y,t));
        lemma_full_relaxed_fma(profile,fused,op,x,y,t);lemma_vec_full_relaxed_fma_lane(profile,fused,fmt,op,a,b,c,i);
    }
    lemma_float_lane_extensionality(out,z,fmt);
}
pub proof fn lemma_full_fma_invalid_zero_inf_ordinary_nan_sign_choices(fmt:FloatFormat)
    ensures full_relaxed_fma_allowed(FloatProfile::Ordinary,true,RelaxedFmaOp::Madd,signed_zero(fmt,false),signed_infinity(fmt,false),signed_zero(fmt,false),positive_canonical_nan(fmt)),
        full_relaxed_fma_allowed(FloatProfile::Ordinary,true,RelaxedFmaOp::Madd,signed_zero(fmt,false),signed_infinity(fmt,false),signed_zero(fmt,false),float_neg(positive_canonical_nan(fmt))),
        positive_canonical_nan(fmt)!=float_neg(positive_canonical_nan(fmt)),
{
    let a=signed_zero(fmt,false);let b=signed_infinity(fmt,false);let c=a;let n=positive_canonical_nan(fmt);
    lemma_signed_zero_order(fmt);lemma_signed_infinity_format(fmt,false);lemma_float_sign_ops(n,n);lemma_fma_nan_relation(FloatProfile::Ordinary,a,b,c,n);
    assert(canonical_nan(n));assert(canonical_nan(float_neg(n)));
}
pub proof fn lemma_full_fma_finite_agrees(profile:FloatProfile,fused:bool,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits,out:FloatBits)
    requires finite_fma_supported(a,b,c),
    ensures full_relaxed_fma(profile,fused,op,a,b,c)==finite_relaxed_fma(profile,fused,op,a,b,c),
        full_relaxed_fma_allowed(profile,fused,op,a,b,c,out)==finite_relaxed_fma_allowed(profile,fused,op,a,b,c,out),
{
    lemma_float_sign_ops(a,a);lemma_neg_scaled(a);
    if effective_fma_fused(profile,fused){
        lemma_finite_fused_fma(op,a,b,c);reveal(round_ties_even);
        assert(!fused_fma_nan_case(op,a,b,c));
    }
}
pub proof fn lemma_vec_full_fma_deterministic_ignores_choice(fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),float_vec_valid(c),
    ensures vec_full_relaxed_fma(FloatProfile::Deterministic,true,fmt,op,a,b,c)==vec_full_relaxed_fma(FloatProfile::Deterministic,false,fmt,op,a,b,c),
{
    let p=FloatProfile::Deterministic;let x=vec_full_relaxed_fma(p,true,fmt,op,a,b,c);let y=vec_full_relaxed_fma(p,false,fmt,op,a,b,c);
    lemma_vec_full_relaxed_fma_lane(p,true,fmt,op,a,b,c,0);lemma_vec_full_relaxed_fma_lane(p,false,fmt,op,a,b,c,0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(x,fmt,i)==#[trigger] float_lane(y,fmt,i) by{
        lemma_vec_full_relaxed_fma_lane(p,true,fmt,op,a,b,c,i);lemma_vec_full_relaxed_fma_lane(p,false,fmt,op,a,b,c,i);
    }
    lemma_float_lane_extensionality(x,y,fmt);
}
}
