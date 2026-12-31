mod wasm_simd_float_relaxed_fma_finite;
use vstd::prelude::*;
use wasm_simd_float_relaxed_fma_finite::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_fused_witness_not_round(op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)
    requires finite_fma_supported(a,b,c),
    ensures !round_ties_even(float_format(a),finite_fma_exact(op,a,b,c),finite_fused_fma(op,a,b,c)),
{lemma_finite_fused_fma(op,a,b,c);}
proof fn incorrect_unfused_witness_not_allowed(profile:FloatProfile,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)
    requires finite_fma_supported(a,b,c),
    ensures !finite_unfused_allowed(profile,op,a,b,c,finite_unfused_fma(op,a,b,c)),
{lemma_finite_unfused_fma(profile,op,a,b,c);}
proof fn incorrect_nonfinite_input_supported(a:FloatBits,b:FloatBits,c:FloatBits)
    requires float_format(a)==float_format(b),float_format(b)==float_format(c),!finite(a)||!finite(b)||!finite(c),
    ensures finite_fma_supported(a,b,c),
{}
proof fn incorrect_nmadd_ignores_first_sign(a:FloatBits)
    ensures fma_lhs(RelaxedFmaOp::Nmadd,a)==a,
{lemma_float_sign_ops(a,a);}
proof fn incorrect_deterministic_fused_choice_changes_vector(fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires vec_finite_relaxed_fma_supported(fmt,a,b,c),
    ensures vec_finite_relaxed_fma(FloatProfile::Deterministic,true,fmt,op,a,b,c)!=vec_finite_relaxed_fma(FloatProfile::Deterministic,false,fmt,op,a,b,c),
{lemma_vec_finite_fma_deterministic_ignores_choice(fmt,op,a,b,c);}
proof fn incorrect_fixed_finite_fma_vector_ambiguous(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,out:Seq<u8>)
    requires vec_finite_relaxed_fma_allowed(profile,fused,fmt,op,a,b,c,out),
    ensures out!=vec_finite_relaxed_fma(profile,fused,fmt,op,a,b,c),
{lemma_vec_finite_relaxed_fma_unique(profile,fused,fmt,op,a,b,c,out);}
proof fn incorrect_finite_fma_can_return_nan(profile:FloatProfile,fused:bool,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)
    requires finite_fma_supported(a,b,c),
    ensures float_nan(finite_relaxed_fma(profile,fused,op,a,b,c))||float_format(finite_relaxed_fma(profile,fused,op,a,b,c))!=float_format(a),
{lemma_finite_relaxed_fma(profile,fused,op,a,b,c);}
}
