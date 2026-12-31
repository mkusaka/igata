mod wasm_simd_float_relaxed_trunc;
use vstd::prelude::*;
use wasm_simd_float_relaxed_trunc::*;
use wasm_simd_float_relaxed_trunc::wasm_simd_float_int_convert::*;
use wasm_simd_float_relaxed_trunc::wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::*;
use wasm_simd_float_relaxed_trunc::wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_simd_float_relaxed_trunc::wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_simd_float_relaxed_trunc::wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;
verus! {
proof fn incorrect_relaxed_in_range_differs_from_sat(v:FloatBits,signed:bool)
    requires relaxed_trunc_in_range(v,signed),
    ensures float_trunc(v,non_sat_i32_kind(signed))!=float_trunc(v,sat_i32_kind(signed)),
{lemma_relaxed_in_range_equals_saturation(v,signed);}
proof fn incorrect_relaxed_r1_nan_is_supported(cfg:RelaxedTruncConfig,signed:bool,v:FloatBits)
    requires effective_trunc_r1(FloatProfile::Ordinary,cfg,signed),float_nan(v),
    ensures relaxed_trunc_i32_supported(FloatProfile::Ordinary,cfg,signed,v),
{}
proof fn incorrect_relaxed_r1_zero_is_supported(cfg:RelaxedTruncConfig,signed:bool,v:FloatBits)
    requires effective_trunc_r1(FloatProfile::Ordinary,cfg,signed),float_zero(v),
    ensures relaxed_trunc_i32_supported(FloatProfile::Ordinary,cfg,signed,v),
{}
proof fn incorrect_relaxed_r1_out_of_range_is_supported(cfg:RelaxedTruncConfig,signed:bool,v:FloatBits)
    requires effective_trunc_r1(FloatProfile::Ordinary,cfg,signed),finite(v),
        trunc_integer(v)<integer_minimum(ValueType::I32,signed)||trunc_integer(v)>integer_maximum(ValueType::I32,signed),
    ensures relaxed_trunc_i32_supported(FloatProfile::Ordinary,cfg,signed,v),
{}
proof fn incorrect_deterministic_relaxed_trunc_differs(cfg:RelaxedTruncConfig,fmt:FloatFormat,signed:bool,a:Seq<u8>,out:Seq<u8>)
    requires float_vec_valid(a),
    ensures vec_relaxed_trunc_allowed(FloatProfile::Deterministic,cfg,fmt,signed,a,out)!=vec_trunc_sat_i32_allowed(fmt,signed,a,out),
{lemma_vec_relaxed_trunc_rzero_supported(FloatProfile::Deterministic,cfg,fmt,signed,a,out);}
proof fn incorrect_supported_relaxed_trunc_vector_differs(profile:FloatProfile,cfg:RelaxedTruncConfig,fmt:FloatFormat,signed:bool,a:Seq<u8>,out:Seq<u8>)
    requires vec_relaxed_trunc_supported(profile,cfg,fmt,signed,a),vec_relaxed_trunc_allowed(profile,cfg,fmt,signed,a,out),
    ensures out!=vec_trunc_sat_i32(fmt,signed,a),
{lemma_vec_relaxed_trunc_total_unique(profile,cfg,fmt,signed,a);}
proof fn incorrect_relaxed_f64_upper_nonzero(profile:FloatProfile,cfg:RelaxedTruncConfig,signed:bool,a:Seq<u8>,out:Seq<u8>)
    requires vec_relaxed_trunc_allowed(profile,cfg,FloatFormat::F64,signed,a,out),
    ensures i32_vector_lane(out,2)!=0||i32_vector_lane(out,3)!=0,
{lemma_vec_relaxed_trunc_f64_zero_upper(profile,cfg,signed,a,out);}
proof fn incorrect_signed_unsigned_relaxed_config_coupled(cfg:RelaxedTruncConfig)
    requires cfg.signed_r1!=cfg.unsigned_r1,
    ensures effective_trunc_r1(FloatProfile::Ordinary,cfg,true)==effective_trunc_r1(FloatProfile::Ordinary,cfg,false),
{}
}
