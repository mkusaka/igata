mod wasm_simd_float_relaxed_fma_divergence;
use vstd::prelude::*;
use wasm_simd_float_relaxed_fma_divergence::*;
use wasm_simd_float_relaxed_fma_divergence::wasm_simd_float_relaxed_fma_finite::*;
use wasm_simd_float_relaxed_fma_divergence::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::*;
use wasm_simd_float_relaxed_fma_divergence::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_simd_float_relaxed_fma_divergence::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_exact_two_scale_is_one(fmt:FloatFormat)
    ensures scaled_magnitude(exact_two(fmt))==two_power(min_subnormal_scale(fmt)),
{lemma_exact_two(fmt);lemma_two_power_positive(min_subnormal_scale(fmt));}
proof fn incorrect_overflow_cancel_fused_is_infinite(fmt:FloatFormat)
    ensures finite_relaxed_fma(FloatProfile::Ordinary,true,RelaxedFmaOp::Madd,max_finite(fmt),exact_two(fmt),float_neg(max_finite(fmt)))==signed_infinity(fmt,false),
{lemma_fma_overflow_cancel_diff(fmt);}
proof fn incorrect_overflow_cancel_unfused_is_finite_max(fmt:FloatFormat)
    ensures finite_relaxed_fma(FloatProfile::Ordinary,false,RelaxedFmaOp::Madd,max_finite(fmt),exact_two(fmt),float_neg(max_finite(fmt)))==max_finite(fmt),
{lemma_fma_overflow_cancel_diff(fmt);}
proof fn incorrect_overflow_cancel_choices_equal(fmt:FloatFormat)
    ensures finite_relaxed_fma(FloatProfile::Ordinary,true,RelaxedFmaOp::Madd,max_finite(fmt),exact_two(fmt),float_neg(max_finite(fmt)))==
        finite_relaxed_fma(FloatProfile::Ordinary,false,RelaxedFmaOp::Madd,max_finite(fmt),exact_two(fmt),float_neg(max_finite(fmt))),
{lemma_fma_overflow_cancel_diff(fmt);}
proof fn incorrect_whole_vector_overflow_cancel_choices_equal(fmt:FloatFormat)
    ensures vec_finite_relaxed_fma(FloatProfile::Ordinary,true,fmt,RelaxedFmaOp::Madd,repeated_float(fmt,max_finite(fmt)),repeated_float(fmt,exact_two(fmt)),repeated_float(fmt,float_neg(max_finite(fmt))))==
        vec_finite_relaxed_fma(FloatProfile::Ordinary,false,fmt,RelaxedFmaOp::Madd,repeated_float(fmt,max_finite(fmt)),repeated_float(fmt,exact_two(fmt)),repeated_float(fmt,float_neg(max_finite(fmt)))),
{lemma_vec_fma_overflow_cancel_diff(fmt);}
}
