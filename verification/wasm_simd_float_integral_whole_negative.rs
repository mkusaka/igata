mod wasm_simd_float_integral_whole;
use vstd::prelude::*;
use wasm_simd_float_integral_whole::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;
verus! {
proof fn incorrect_integral_lane_byte_differs(v:Seq<u8>,fmt:FloatFormat,i:nat,k:nat)
    requires float_lane_valid(v,fmt,i),k<float_width(fmt),
    ensures word_byte(float_raw(float_lane(v,fmt,i)),k)!=v[(i*float_width(fmt)+k) as int],
{lemma_float_lane_byte(v,fmt,i,k);}
proof fn incorrect_integral_same_float_lanes_different_vector(a:Seq<u8>,b:Seq<u8>,fmt:FloatFormat)
    requires float_vec_valid(a),float_vec_valid(b),
        forall |i:nat|(i+1)*float_width(fmt)<=16 ==> float_lane(a,fmt,i)==#[trigger] float_lane(b,fmt,i),
    ensures a!=b,
{lemma_float_lane_extensionality(a,b,fmt);}
proof fn incorrect_deterministic_integral_whole_can_differ(fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,out:Seq<u8>)
    requires vec_integral_unique_pre(FloatProfile::Deterministic,fmt,op,a,out),
    ensures !vec_integral_unique_post(fmt,op,a,out),
{lemma_vec_integral_unique_wrapped(FloatProfile::Deterministic,fmt,op,a,out);}
proof fn incorrect_ordinary_integral_whole_can_differ(fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,out:Seq<u8>)
    requires vec_integral_unique_pre(FloatProfile::Ordinary,fmt,op,a,out),
    ensures !vec_integral_unique_post(fmt,op,a,out),
{lemma_vec_integral_unique_wrapped(FloatProfile::Ordinary,fmt,op,a,out);}
}
