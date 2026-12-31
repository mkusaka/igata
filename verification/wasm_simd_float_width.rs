//! Independent standard SIMD float width conversion: f64x2.promote_low_f32x4
//! and f32x4.demote_f64x2_zero. Ordinary NaN outputs are relational.
#[path="wasm_simd_float_integral_whole.rs"]
pub mod wasm_simd_float_integral_whole;
use vstd::prelude::*;
use wasm_simd_float_integral_whole::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::signed_infinity;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub open spec fn width_witness(op:WidthConversion,v:FloatBits)->FloatBits{
    if float_nan(v){positive_canonical_nan(width_dst(op))}
    else if float_inf(v){signed_infinity(width_dst(op),float_sign(v))}
    else{width_finite_result(op,v)}
}
pub proof fn lemma_width_witness_total(profile:FloatProfile,op:WidthConversion,v:FloatBits)
    requires float_format(v)==width_src(op),
    ensures float_format(width_witness(op,v))==width_dst(op),width_result_allowed(profile,op,v,width_witness(op,v)),
        forall |out:FloatBits| #[trigger] width_result_allowed(profile,op,v,out)&&(!float_nan(v)||profile==FloatProfile::Deterministic)==>out==width_witness(op,v),
{
    if float_nan(v){
        lemma_width_special_nan(profile,op,v,width_witness(op,v));
        assert forall |out:FloatBits| #[trigger] width_result_allowed(profile,op,v,out)&&profile==FloatProfile::Deterministic implies out==width_witness(op,v) by{
            lemma_width_special_nan(profile,op,v,out);
        }
    }else if float_inf(v){lemma_width_special_infinity(profile,op,v);}
    else{lemma_finite_width_total(profile,op,v);}
}
pub open spec fn vec_width_lane_witness(op:WidthConversion,a:Seq<u8>,i:nat)->FloatBits{
    if i<2{width_witness(op,float_lane(a,width_src(op),i))}else{signed_zero(width_dst(op),false)}
}
pub open spec fn vec_width(op:WidthConversion,a:Seq<u8>)->Seq<u8>{
    pack_float_values(width_dst(op),|i:nat|vec_width_lane_witness(op,a,i))
}
pub open spec fn vec_width_allowed(profile:FloatProfile,op:WidthConversion,a:Seq<u8>,out:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(out)&&forall |i:nat|(i+1)*float_width(width_dst(op))<=16 ==>
       if i<2{width_result_allowed(profile,op,float_lane(a,width_src(op),i),#[trigger] float_lane(out,width_dst(op),i))}
       else{float_lane(out,width_dst(op),i)==signed_zero(width_dst(op),false)}
}
pub proof fn lemma_vec_width_lane(profile:FloatProfile,op:WidthConversion,a:Seq<u8>,i:nat)
    requires float_vec_valid(a),(i+1)*float_width(width_dst(op))<=16,
    ensures float_vec_valid(vec_width(op,a)),float_lane(vec_width(op,a),width_dst(op),i)==vec_width_lane_witness(op,a,i),
        if i<2{width_result_allowed(profile,op,float_lane(a,width_src(op),i),float_lane(vec_width(op,a),width_dst(op),i))}
        else{float_lane(vec_width(op,a),width_dst(op),i)==signed_zero(width_dst(op),false)},
{
    if i<2{
        assert((i+1)*float_width(width_src(op))<=16);
        lemma_width_witness_total(profile,op,float_lane(a,width_src(op),i));
    }
    lemma_pack_float_value(width_dst(op),|j:nat|vec_width_lane_witness(op,a,j),i);
}
pub proof fn lemma_vec_width_total(profile:FloatProfile,op:WidthConversion,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures vec_width_allowed(profile,op,a,vec_width(op,a)),
{
    let z=vec_width(op,a);let dst=width_dst(op);lemma_vec_width_lane(profile,op,a,0);
    assert forall |i:nat|(i+1)*float_width(dst)<=16 implies
        if i<2{width_result_allowed(profile,op,float_lane(a,width_src(op),i),#[trigger] float_lane(z,dst,i))}
        else{float_lane(z,dst,i)==signed_zero(dst,false)} by{lemma_vec_width_lane(profile,op,a,i);}
}
pub proof fn lemma_vec_width_unique(profile:FloatProfile,op:WidthConversion,a:Seq<u8>,out:Seq<u8>)
    requires vec_width_allowed(profile,op,a,out),
        profile==FloatProfile::Deterministic||forall |i:nat|i<2==>!float_nan(#[trigger] float_lane(a,width_src(op),i)),
    ensures out==vec_width(op,a),
{
    let z=vec_width(op,a);let dst=width_dst(op);lemma_vec_width_total(profile,op,a);
    assert forall |i:nat|(i+1)*float_width(dst)<=16 implies float_lane(out,dst,i)==#[trigger] float_lane(z,dst,i) by{
        lemma_vec_width_lane(profile,op,a,i);
        assert(if i<2{width_result_allowed(profile,op,float_lane(a,width_src(op),i),float_lane(out,dst,i))}
            else{float_lane(out,dst,i)==signed_zero(dst,false)});
        if i<2{
            let v=float_lane(a,width_src(op),i);assert(profile==FloatProfile::Deterministic||!float_nan(v));
            lemma_width_witness_total(profile,op,v);
        }
    }
    lemma_float_lane_extensionality(out,z,dst);
}
pub proof fn lemma_vec_demote_upper_zero(profile:FloatProfile,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures float_lane(vec_width(WidthConversion::Demote,a),FloatFormat::F32,2)==signed_zero(FloatFormat::F32,false),
      float_lane(vec_width(WidthConversion::Demote,a),FloatFormat::F32,3)==signed_zero(FloatFormat::F32,false),
{
    lemma_vec_width_lane(profile,WidthConversion::Demote,a,2);
    lemma_vec_width_lane(profile,WidthConversion::Demote,a,3);
}
pub proof fn lemma_vec_promote_low_ignores_upper(profile:FloatProfile,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),
        float_lane(a,FloatFormat::F32,0)==float_lane(b,FloatFormat::F32,0),
        float_lane(a,FloatFormat::F32,1)==float_lane(b,FloatFormat::F32,1),
    ensures vec_width(WidthConversion::Promote,a)==vec_width(WidthConversion::Promote,b),
{
    let fmt=FloatFormat::F64;let x=vec_width(WidthConversion::Promote,a);let y=vec_width(WidthConversion::Promote,b);
    lemma_vec_width_lane(profile,WidthConversion::Promote,a,0);lemma_vec_width_lane(profile,WidthConversion::Promote,b,0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(x,fmt,i)==#[trigger] float_lane(y,fmt,i) by{
        assert(i==0||i==1);lemma_vec_width_lane(profile,WidthConversion::Promote,a,i);lemma_vec_width_lane(profile,WidthConversion::Promote,b,i);
    }
    lemma_float_lane_extensionality(x,y,fmt);
}
pub open spec fn vec_f32_low_zero(a:Seq<u8>)->Seq<u8>{
    pack_float_values(FloatFormat::F32,|i:nat|if i<2{float_lane(a,FloatFormat::F32,i)}else{signed_zero(FloatFormat::F32,false)})
}
pub proof fn lemma_vec_width_finite_low_roundtrip(profile:FloatProfile,a:Seq<u8>)
    requires float_vec_valid(a),finite(float_lane(a,FloatFormat::F32,0)),finite(float_lane(a,FloatFormat::F32,1)),
    ensures vec_width(WidthConversion::Demote,vec_width(WidthConversion::Promote,a))==vec_f32_low_zero(a),
{
    let fmt=FloatFormat::F32;let w=vec_width(WidthConversion::Promote,a);let z=vec_width(WidthConversion::Demote,w);let expected=vec_f32_low_zero(a);
    lemma_vec_width_lane(profile,WidthConversion::Promote,a,0);lemma_vec_width_lane(profile,WidthConversion::Demote,w,0);
    lemma_pack_float_value(fmt,|j:nat|if j<2{float_lane(a,fmt,j)}else{signed_zero(fmt,false)},0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(z,fmt,i)==#[trigger] float_lane(expected,fmt,i) by{
        lemma_pack_float_value(fmt,|j:nat|if j<2{float_lane(a,fmt,j)}else{signed_zero(fmt,false)},i);
        lemma_vec_width_lane(profile,WidthConversion::Demote,w,i);
        if i<2{
            let v=float_lane(a,fmt,i);assert(i==0||i==1);lemma_all_finite_promote_exact(profile,v);
            lemma_vec_width_lane(profile,WidthConversion::Promote,a,i);
            assert(float_lane(w,FloatFormat::F64,i)==exact_promote(v));
            assert(finite(float_lane(w,FloatFormat::F64,i)));
        }
    }
    lemma_float_lane_extensionality(z,expected,fmt);
}
}
