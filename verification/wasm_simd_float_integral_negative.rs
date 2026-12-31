mod wasm_simd_float_integral;
use vstd::prelude::*;
use wasm_simd_float_integral::*;
use wasm_simd_float_integral::wasm_float_integral::*;
use wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_rounded_vector_not_total(profile:FloatProfile,fmt:FloatFormat,op:IntegralRound,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures !vec_integral_allowed(profile,fmt,op,a,vec_integral(fmt,op,a)),
{lemma_vec_integral_total(profile,fmt,op,a);}
proof fn incorrect_deterministic_integral_lane_ambiguous(fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,out:Seq<u8>,i:nat)
    requires vec_integral_allowed(FloatProfile::Deterministic,fmt,op,a,out),float_lane_valid(a,fmt,i),
    ensures float_lane(out,fmt,i)!=float_lane(vec_integral(fmt,op,a),fmt,i),
{lemma_vec_integral_lane_unique(FloatProfile::Deterministic,fmt,op,a,out,i);}
proof fn incorrect_non_nan_integral_lane_ambiguous(fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,out:Seq<u8>,i:nat)
    requires vec_integral_allowed(FloatProfile::Ordinary,fmt,op,a,out),float_lane_valid(a,fmt,i),!float_nan(float_lane(a,fmt,i)),
    ensures float_lane(out,fmt,i)!=float_lane(vec_integral(fmt,op,a),fmt,i),
{lemma_vec_integral_lane_unique(FloatProfile::Ordinary,fmt,op,a,out,i);}
proof fn incorrect_negative_zero_loses_sign()
    ensures float_lane(vec_integral(FloatFormat::F32,IntegralRound::Ceil,
        pack_float_values(FloatFormat::F32,|i:nat|signed_zero(FloatFormat::F32,true))),FloatFormat::F32,0)==signed_zero(FloatFormat::F32,false),
{
    let fmt=FloatFormat::F32;let z=signed_zero(fmt,true);let a=pack_float_values(fmt,|i:nat|z);
    lemma_pack_float_value(fmt,|i:nat|z,0);lemma_signed_zero_order(fmt);
    lemma_vec_integral_lane(FloatProfile::Deterministic,fmt,IntegralRound::Ceil,a,0);
    lemma_integral_round_exact(z,IntegralRound::Ceil);
}
proof fn incorrect_vector_integral_nan_changes_width(fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),float_nan(float_lane(a,fmt,i)),
    ensures float_format(float_lane(vec_integral(fmt,op,a),fmt,i))!=fmt,
{lemma_vec_integral_lane(FloatProfile::Deterministic,fmt,op,a,i);}
}
