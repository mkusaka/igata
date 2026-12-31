//! Whole-vector relations and uniqueness for the independent standard float
//! sign-only ops, comparison masks, and min/max (not pmin/pmax).
#[path="wasm_simd_float_unique.rs"]
pub mod wasm_simd_float_unique;
use vstd::prelude::*;
use wasm_simd_float_unique::*;
use wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;
verus! {
pub open spec fn vec_sign_allowed(fmt:FloatFormat,op:FloatVecSign,a:Seq<u8>,out:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(out)&&forall |i:nat|(i+1)*float_width(fmt)<=16==>
        #[trigger] float_lane(out,fmt,i)==sign_lane(op,float_lane(a,fmt,i))
}
pub proof fn lemma_vec_sign_total(fmt:FloatFormat,op:FloatVecSign,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures vec_sign_allowed(fmt,op,a,vec_sign(fmt,op,a)),
{
    let z=vec_sign(fmt,op,a);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies #[trigger] float_lane(z,fmt,i)==sign_lane(op,float_lane(a,fmt,i)) by{
        lemma_vec_sign_lane(fmt,op,a,i);
    }
}
pub proof fn lemma_vec_sign_unique(fmt:FloatFormat,op:FloatVecSign,a:Seq<u8>,out:Seq<u8>)
    requires vec_sign_allowed(fmt,op,a,out),
    ensures out==vec_sign(fmt,op,a),
{
    let z=vec_sign(fmt,op,a);lemma_vec_sign_total(fmt,op,a);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(out,fmt,i)==#[trigger] float_lane(z,fmt,i) by{
        assert(float_lane(out,fmt,i)==sign_lane(op,float_lane(a,fmt,i)));
        assert(float_lane(z,fmt,i)==sign_lane(op,float_lane(a,fmt,i)));
    }
    lemma_float_lane_extensionality(out,z,fmt);
}
pub proof fn lemma_vec_neg_involution(fmt:FloatFormat,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures vec_sign(fmt,FloatVecSign::Neg,vec_sign(fmt,FloatVecSign::Neg,a))==a,
{
    let z=vec_sign(fmt,FloatVecSign::Neg,a);let zz=vec_sign(fmt,FloatVecSign::Neg,z);
    lemma_vec_sign_total(fmt,FloatVecSign::Neg,a);lemma_vec_sign_total(fmt,FloatVecSign::Neg,z);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(zz,fmt,i)==#[trigger] float_lane(a,fmt,i) by{
        let v=float_lane(a,fmt,i);lemma_float_sign_ops(v,v);
        lemma_vec_sign_lane(fmt,FloatVecSign::Neg,a,i);lemma_vec_sign_lane(fmt,FloatVecSign::Neg,z,i);
    }
    lemma_float_lane_extensionality(zz,a,fmt);
}
pub proof fn lemma_vec_abs_idempotent(fmt:FloatFormat,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures vec_sign(fmt,FloatVecSign::Abs,vec_sign(fmt,FloatVecSign::Abs,a))==vec_sign(fmt,FloatVecSign::Abs,a),
{
    let z=vec_sign(fmt,FloatVecSign::Abs,a);let zz=vec_sign(fmt,FloatVecSign::Abs,z);
    lemma_vec_sign_total(fmt,FloatVecSign::Abs,a);lemma_vec_sign_total(fmt,FloatVecSign::Abs,z);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(zz,fmt,i)==#[trigger] float_lane(z,fmt,i) by{
        let v=float_lane(a,fmt,i);lemma_vec_sign_lane(fmt,FloatVecSign::Abs,a,i);lemma_vec_sign_lane(fmt,FloatVecSign::Abs,z,i);
        match v{
            FloatBits::F32(x)=>{assert(((x&0x7fff_ffffu32)&0x7fff_ffffu32)==x&0x7fff_ffffu32)by(bit_vector);},
            FloatBits::F64(x)=>{assert(((x&0x7fff_ffff_ffff_ffffu64)&0x7fff_ffff_ffff_ffffu64)==x&0x7fff_ffff_ffff_ffffu64)by(bit_vector);},
        }
    }
    lemma_float_lane_extensionality(zz,z,fmt);
}
pub open spec fn vec_float_compare_allowed(fmt:FloatFormat,op:FloatCompare,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(b)&&float_vec_valid(out)&&forall |i:nat|(i+1)*float_width(fmt)<=16==>
        #[trigger] load_le_width(out,i*float_width(fmt),float_width(fmt))==Some(float_lane_compare_mask(fmt,op,float_lane(a,fmt,i),float_lane(b,fmt,i)))
}
pub proof fn lemma_vec_float_compare_total(fmt:FloatFormat,op:FloatCompare,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),
    ensures vec_float_compare_allowed(fmt,op,a,b,vec_float_compare(fmt,op,a,b)),
{
    let z=vec_float_compare(fmt,op,a,b);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
        #[trigger] load_le_width(z,i*float_width(fmt),float_width(fmt))==Some(float_lane_compare_mask(fmt,op,float_lane(a,fmt,i),float_lane(b,fmt,i))) by{
        lemma_vec_float_compare_lane(fmt,op,a,b,i);
    }
}
pub proof fn lemma_vec_float_compare_unique(fmt:FloatFormat,op:FloatCompare,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires vec_float_compare_allowed(fmt,op,a,b,out),
    ensures out==vec_float_compare(fmt,op,a,b),
{
    let z=vec_float_compare(fmt,op,a,b);lemma_vec_float_compare_total(fmt,op,a,b);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(out,fmt,i)==#[trigger] float_lane(z,fmt,i) by{
        let w=float_width(fmt);let mask=float_lane_compare_mask(fmt,op,float_lane(a,fmt,i),float_lane(b,fmt,i));
        assert(load_le_width(out,i*w,w)==Some(mask));
        assert(load_le_width(z,i*w,w)==Some(mask));
    }
    lemma_float_lane_extensionality(out,z,fmt);
}
pub proof fn lemma_vec_float_compare_nan_lane(fmt:FloatFormat,op:FloatCompare,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),float_lane_valid(b,fmt,i),float_nan(float_lane(a,fmt,i))||float_nan(float_lane(b,fmt,i)),
    ensures load_le_width(vec_float_compare(fmt,op,a,b),i*float_width(fmt),float_width(fmt))==
        Some(if op==FloatCompare::Ne{if fmt==FloatFormat::F32{0xffff_ffffu64}else{u64::MAX}}else{0u64}),
{
    lemma_float_compare_nan(float_lane(a,fmt,i),float_lane(b,fmt,i));
    lemma_vec_float_compare_lane(fmt,op,a,b,i);
}
pub open spec fn vec_minmax_allowed(profile:FloatProfile,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(b)&&float_vec_valid(out)&&forall |i:nat|(i+1)*float_width(fmt)<=16==>
        #[trigger] minmax_result_allowed(profile,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(out,fmt,i))
}
pub proof fn lemma_vec_minmax_total(profile:FloatProfile,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),
    ensures vec_minmax_allowed(profile,fmt,op,a,b,vec_minmax(fmt,op,a,b)),
{
    let z=vec_minmax(fmt,op,a,b);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
        #[trigger] minmax_result_allowed(profile,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(z,fmt,i)) by{
        lemma_vec_minmax_lane(profile,fmt,op,a,b,i);
    }
}
pub proof fn lemma_vec_minmax_unique(profile:FloatProfile,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires vec_minmax_allowed(profile,fmt,op,a,b,out),
        profile==FloatProfile::Deterministic||forall |i:nat|(i+1)*float_width(fmt)<=16==>
            !float_nan(#[trigger] float_lane(a,fmt,i))&&!float_nan(float_lane(b,fmt,i)),
    ensures out==vec_minmax(fmt,op,a,b),
{
    let z=vec_minmax(fmt,op,a,b);lemma_vec_minmax_total(profile,fmt,op,a,b);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(out,fmt,i)==#[trigger] float_lane(z,fmt,i) by{
        let x=float_lane(a,fmt,i);let y=float_lane(b,fmt,i);let o=float_lane(out,fmt,i);let w=float_lane(z,fmt,i);
        assert(minmax_result_allowed(profile,op,x,y,o));assert(minmax_result_allowed(profile,op,x,y,w));
        assert(profile==FloatProfile::Deterministic||!float_nan(x)&&!float_nan(y));
        if float_nan(x)||float_nan(y){lemma_nan_result_profile(profile,x,y,o);lemma_nan_result_profile(profile,x,y,w);}
        else{lemma_non_nan_minmax(x,y);}
    }
    lemma_float_lane_extensionality(out,z,fmt);
}
pub open spec fn vec_zero(fmt:FloatFormat,negative:bool)->Seq<u8>{pack_float_values(fmt,|i:nat|signed_zero(fmt,negative))}
pub proof fn lemma_vec_minmax_opposite_zero(profile:FloatProfile,fmt:FloatFormat)
    ensures vec_minmax(fmt,FloatMinMax::Min,vec_zero(fmt,false),vec_zero(fmt,true))==vec_zero(fmt,true),
        vec_minmax(fmt,FloatMinMax::Max,vec_zero(fmt,false),vec_zero(fmt,true))==vec_zero(fmt,false),
{
    let a=vec_zero(fmt,false);let b=vec_zero(fmt,true);let lo=vec_minmax(fmt,FloatMinMax::Min,a,b);let hi=vec_minmax(fmt,FloatMinMax::Max,a,b);
    lemma_signed_zero_order(fmt);lemma_vec_minmax_total(profile,fmt,FloatMinMax::Min,a,b);lemma_vec_minmax_total(profile,fmt,FloatMinMax::Max,a,b);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(lo,fmt,i)==#[trigger] float_lane(b,fmt,i) by{
        lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,false),i);lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,true),i);
        lemma_vec_minmax_lane(profile,fmt,FloatMinMax::Min,a,b,i);
    }
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(hi,fmt,i)==#[trigger] float_lane(a,fmt,i) by{
        lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,false),i);lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,true),i);
        lemma_vec_minmax_lane(profile,fmt,FloatMinMax::Max,a,b,i);
    }
    lemma_float_lane_extensionality(lo,b,fmt);lemma_float_lane_extensionality(hi,a,fmt);
}
}
