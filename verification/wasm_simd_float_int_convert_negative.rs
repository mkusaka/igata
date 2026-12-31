mod wasm_simd_float_int_convert;
use vstd::prelude::*;
use wasm_simd_float_int_convert::*;
use wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::*;
use wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::*;
use wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;
verus! {
proof fn incorrect_saturating_i32_lane_can_trap(v:FloatBits,signed:bool)
    ensures float_trunc(v,sat_i32_kind(signed))!=IntegerConversionOutcome::Value(Value::I32(sat_i32_word(v,signed))),
{lemma_sat_i32_word_total(v,signed);}
proof fn incorrect_f64x2_trunc_sat_upper_nonzero(signed:bool,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures i32_vector_lane(vec_trunc_sat_i32(FloatFormat::F64,signed,a),2)!=0||
        i32_vector_lane(vec_trunc_sat_i32(FloatFormat::F64,signed,a),3)!=0,
{lemma_vec_trunc_sat_f64_zero_upper(signed,a);}
proof fn incorrect_saturating_i32_vector_can_differ(fmt:FloatFormat,signed:bool,a:Seq<u8>,out:Seq<u8>)
    requires vec_trunc_sat_i32_allowed(fmt,signed,a,out),
    ensures out!=vec_trunc_sat_i32(fmt,signed,a),
{lemma_vec_trunc_sat_i32_unique(fmt,signed,a,out);}
proof fn incorrect_integer_conversion_vector_can_differ(fmt:FloatFormat,signed:bool,a:Seq<u8>,out:Seq<u8>)
    requires vec_convert_i32_allowed(fmt,signed,a,out),
    ensures out!=vec_convert_i32(fmt,signed,a),
{lemma_vec_convert_i32_unique(fmt,signed,a,out);}
proof fn incorrect_f64x2_convert_low_uses_upper(signed:bool,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),i32_vector_lane(a,0)==i32_vector_lane(b,0),i32_vector_lane(a,1)==i32_vector_lane(b,1),
    ensures vec_convert_i32(FloatFormat::F64,signed,a)!=vec_convert_i32(FloatFormat::F64,signed,b),
{lemma_convert_low_ignores_upper(signed,a,b);}
proof fn incorrect_integer_conversion_loses_sign(fmt:FloatFormat,a:Seq<u8>,i:nat)
    requires float_vec_valid(a),(i+1)*float_width(fmt)<=16,
        decode_integer(Value::I32(i32_vector_lane(a,i)),true)<0,
    ensures !float_sign(float_lane(vec_convert_i32(fmt,true,a),fmt,i)),
{lemma_vec_convert_i32_lane(fmt,true,a,i);}
}
