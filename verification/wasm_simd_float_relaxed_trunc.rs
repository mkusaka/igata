//! Independent restricted relaxed i32 truncation. Deterministic and fixed
//! option zero saturate for all inputs. For fixed alternative option one,
//! the modeled domain is only finite nonzero values with in-range truncation.
//! Other option-one cases (NaNs, infinities, zeros, out of range) are omitted.
#[path="wasm_simd_float_int_convert.rs"]
pub mod wasm_simd_float_int_convert;
use vstd::prelude::*;
use wasm_simd_float_int_convert::*;
use wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::*;
use wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;
verus! {
pub ghost struct RelaxedTruncConfig {pub signed_r1:bool,pub unsigned_r1:bool}
pub open spec fn effective_trunc_r1(profile:FloatProfile,cfg:RelaxedTruncConfig,signed:bool)->bool{
    profile!=FloatProfile::Deterministic&&(if signed{cfg.signed_r1}else{cfg.unsigned_r1})
}
pub open spec fn non_sat_i32_kind(signed:bool)->TruncKind{TruncKind{dest:ValueType::I32,signed,saturating:false}}
pub open spec fn relaxed_trunc_in_range(v:FloatBits,signed:bool)->bool{
    finite(v)&&!float_zero(v)&&integer_minimum(ValueType::I32,signed)<=trunc_integer(v)<=integer_maximum(ValueType::I32,signed)
}
pub open spec fn relaxed_trunc_i32_supported(profile:FloatProfile,cfg:RelaxedTruncConfig,signed:bool,v:FloatBits)->bool{
    !effective_trunc_r1(profile,cfg,signed)||relaxed_trunc_in_range(v,signed)
}
pub open spec fn relaxed_trunc_i32_allowed(profile:FloatProfile,cfg:RelaxedTruncConfig,signed:bool,v:FloatBits,out:u32)->bool{
    relaxed_trunc_i32_supported(profile,cfg,signed,v)&&
        if effective_trunc_r1(profile,cfg,signed){float_trunc(v,non_sat_i32_kind(signed))==IntegerConversionOutcome::Value(Value::I32(out))}
        else{float_trunc(v,sat_i32_kind(signed))==IntegerConversionOutcome::Value(Value::I32(out))}
}
pub proof fn lemma_relaxed_in_range_equals_saturation(v:FloatBits,signed:bool)
    requires relaxed_trunc_in_range(v,signed),
    ensures float_trunc(v,non_sat_i32_kind(signed))==float_trunc(v,sat_i32_kind(signed)),
        float_trunc(v,non_sat_i32_kind(signed))==IntegerConversionOutcome::Value(Value::I32(sat_i32_word(v,signed))),
        decode_integer(Value::I32(sat_i32_word(v,signed)),signed)==trunc_integer(v),
{
    lemma_trunc_finite(v,non_sat_i32_kind(signed));lemma_trunc_finite(v,sat_i32_kind(signed));lemma_sat_i32_word_total(v,signed);
    assert(clamp_integer(ValueType::I32,signed,trunc_integer(v))==trunc_integer(v));
}
pub proof fn lemma_relaxed_trunc_i32_witness(profile:FloatProfile,cfg:RelaxedTruncConfig,signed:bool,v:FloatBits)
    requires relaxed_trunc_i32_supported(profile,cfg,signed,v),
    ensures relaxed_trunc_i32_allowed(profile,cfg,signed,v,sat_i32_word(v,signed)),
        forall |out:u32| #[trigger] relaxed_trunc_i32_allowed(profile,cfg,signed,v,out)==>out==sat_i32_word(v,signed),
{
    lemma_sat_i32_word_total(v,signed);
    if effective_trunc_r1(profile,cfg,signed){lemma_relaxed_in_range_equals_saturation(v,signed);}
}
pub proof fn lemma_relaxed_trunc_scalar_equiv(profile:FloatProfile,cfg:RelaxedTruncConfig,signed:bool,v:FloatBits,out:u32)
    requires relaxed_trunc_i32_supported(profile,cfg,signed,v),
    ensures relaxed_trunc_i32_allowed(profile,cfg,signed,v,out)==(float_trunc(v,sat_i32_kind(signed))==IntegerConversionOutcome::Value(Value::I32(out))),
{
    if effective_trunc_r1(profile,cfg,signed){lemma_relaxed_in_range_equals_saturation(v,signed);}
}
pub open spec fn vec_relaxed_trunc_supported(profile:FloatProfile,cfg:RelaxedTruncConfig,fmt:FloatFormat,signed:bool,a:Seq<u8>)->bool{
    float_vec_valid(a)&&forall |i:nat|(i+1)*float_width(fmt)<=16==>#[trigger] relaxed_trunc_i32_supported(profile,cfg,signed,float_lane(a,fmt,i))
}
pub open spec fn vec_relaxed_trunc_allowed(profile:FloatProfile,cfg:RelaxedTruncConfig,fmt:FloatFormat,signed:bool,a:Seq<u8>,out:Seq<u8>)->bool{
    vec_relaxed_trunc_supported(profile,cfg,fmt,signed,a)&&float_vec_valid(out)&&forall |i:nat|i<4==>
        if (i+1)*float_width(fmt)<=16{relaxed_trunc_i32_allowed(profile,cfg,signed,float_lane(a,fmt,i),#[trigger] i32_vector_lane(out,i))}
        else{i32_vector_lane(out,i)==0}
}
pub proof fn lemma_vec_relaxed_trunc_equiv(profile:FloatProfile,cfg:RelaxedTruncConfig,fmt:FloatFormat,signed:bool,a:Seq<u8>,out:Seq<u8>)
    requires vec_relaxed_trunc_supported(profile,cfg,fmt,signed,a),
    ensures vec_relaxed_trunc_allowed(profile,cfg,fmt,signed,a,out)==vec_trunc_sat_i32_allowed(fmt,signed,a,out),
{
    if vec_relaxed_trunc_allowed(profile,cfg,fmt,signed,a,out){
        assert forall |i:nat|i<4 implies if (i+1)*float_width(fmt)<=16{
            float_trunc(float_lane(a,fmt,i),sat_i32_kind(signed))==IntegerConversionOutcome::Value(Value::I32(#[trigger] i32_vector_lane(out,i)))
        }else{i32_vector_lane(out,i)==0} by{
            assert(if (i+1)*float_width(fmt)<=16{relaxed_trunc_i32_allowed(profile,cfg,signed,float_lane(a,fmt,i),i32_vector_lane(out,i))}else{i32_vector_lane(out,i)==0});
            if (i+1)*float_width(fmt)<=16{lemma_relaxed_trunc_scalar_equiv(profile,cfg,signed,float_lane(a,fmt,i),i32_vector_lane(out,i));}
        }
        assert(vec_trunc_sat_i32_allowed(fmt,signed,a,out));
    }
    if vec_trunc_sat_i32_allowed(fmt,signed,a,out){
        assert forall |i:nat|i<4 implies if (i+1)*float_width(fmt)<=16{
            relaxed_trunc_i32_allowed(profile,cfg,signed,float_lane(a,fmt,i),#[trigger] i32_vector_lane(out,i))
        }else{i32_vector_lane(out,i)==0} by{
            assert(if (i+1)*float_width(fmt)<=16{float_trunc(float_lane(a,fmt,i),sat_i32_kind(signed))==IntegerConversionOutcome::Value(Value::I32(i32_vector_lane(out,i)))}else{i32_vector_lane(out,i)==0});
            if (i+1)*float_width(fmt)<=16{lemma_relaxed_trunc_scalar_equiv(profile,cfg,signed,float_lane(a,fmt,i),i32_vector_lane(out,i));}
        }
        assert(vec_relaxed_trunc_allowed(profile,cfg,fmt,signed,a,out));
    }
}
pub proof fn lemma_vec_relaxed_trunc_total_unique(profile:FloatProfile,cfg:RelaxedTruncConfig,fmt:FloatFormat,signed:bool,a:Seq<u8>)
    requires vec_relaxed_trunc_supported(profile,cfg,fmt,signed,a),
    ensures vec_relaxed_trunc_allowed(profile,cfg,fmt,signed,a,vec_trunc_sat_i32(fmt,signed,a)),
        forall |out:Seq<u8>| #[trigger] vec_relaxed_trunc_allowed(profile,cfg,fmt,signed,a,out)==>out==vec_trunc_sat_i32(fmt,signed,a),
{
    lemma_vec_trunc_sat_i32_total(fmt,signed,a);lemma_vec_relaxed_trunc_equiv(profile,cfg,fmt,signed,a,vec_trunc_sat_i32(fmt,signed,a));
    assert forall |out:Seq<u8>| #[trigger] vec_relaxed_trunc_allowed(profile,cfg,fmt,signed,a,out) implies out==vec_trunc_sat_i32(fmt,signed,a) by{
        lemma_vec_relaxed_trunc_equiv(profile,cfg,fmt,signed,a,out);lemma_vec_trunc_sat_i32_unique(fmt,signed,a,out);
    }
}
pub proof fn lemma_vec_relaxed_trunc_rzero_supported(profile:FloatProfile,cfg:RelaxedTruncConfig,fmt:FloatFormat,signed:bool,a:Seq<u8>,out:Seq<u8>)
    requires float_vec_valid(a),!effective_trunc_r1(profile,cfg,signed),
    ensures vec_relaxed_trunc_supported(profile,cfg,fmt,signed,a),
        vec_relaxed_trunc_allowed(profile,cfg,fmt,signed,a,out)==vec_trunc_sat_i32_allowed(fmt,signed,a,out),
{
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies #[trigger] relaxed_trunc_i32_supported(profile,cfg,signed,float_lane(a,fmt,i)) by{};
    lemma_vec_relaxed_trunc_equiv(profile,cfg,fmt,signed,a,out);
}
pub proof fn lemma_vec_relaxed_trunc_f64_zero_upper(profile:FloatProfile,cfg:RelaxedTruncConfig,signed:bool,a:Seq<u8>,out:Seq<u8>)
    requires vec_relaxed_trunc_allowed(profile,cfg,FloatFormat::F64,signed,a,out),
    ensures i32_vector_lane(out,2)==0,i32_vector_lane(out,3)==0,
{
    lemma_vec_relaxed_trunc_equiv(profile,cfg,FloatFormat::F64,signed,a,out);lemma_vec_trunc_sat_i32_unique(FloatFormat::F64,signed,a,out);
    lemma_vec_trunc_sat_f64_zero_upper(signed,a);
}
}
