mod wasm_simd_float_relaxed_fma_full;
use vstd::prelude::*;
use wasm_simd_float_relaxed_fma_full::*;
use wasm_simd_float_relaxed_fma_full::wasm_simd_float_relaxed_fma_finite::*;
use wasm_simd_float_relaxed_fma_full::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_relaxed_fma_full::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::*;
use wasm_simd_float_relaxed_fma_full::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::*;
use wasm_simd_float_relaxed_fma_full::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_ternary_nan_relation_returns_number(profile:FloatProfile,a:FloatBits,b:FloatBits,c:FloatBits,out:FloatBits)
    requires fma_formats_match(a,b,c),fma_nan_result_allowed(profile,a,b,c,out),
    ensures !float_nan(out),
{lemma_fma_nan_relation(profile,a,b,c,out);}
proof fn incorrect_invalid_zero_inf_fused_not_nan(fmt:FloatFormat)
    ensures !float_nan(full_fused_fma(RelaxedFmaOp::Madd,signed_zero(fmt,false),signed_infinity(fmt,false),signed_zero(fmt,false))),
{
    let a=signed_zero(fmt,false);let b=signed_infinity(fmt,false);lemma_signed_zero_order(fmt);lemma_signed_infinity_format(fmt,false);
    lemma_full_fused_fma(FloatProfile::Ordinary,RelaxedFmaOp::Madd,a,b,a);
    lemma_fma_nan_relation(FloatProfile::Ordinary,a,b,a,full_fused_fma(RelaxedFmaOp::Madd,a,b,a));
}
proof fn incorrect_opposite_infinity_fused_not_nan(fmt:FloatFormat)
    ensures !float_nan(full_fused_fma(RelaxedFmaOp::Madd,signed_infinity(fmt,false),signed_infinity(fmt,false),signed_infinity(fmt,true))),
{
    let a=signed_infinity(fmt,false);let c=signed_infinity(fmt,true);lemma_signed_infinity_format(fmt,false);lemma_signed_infinity_format(fmt,true);
    lemma_full_fused_fma(FloatProfile::Ordinary,RelaxedFmaOp::Madd,a,a,c);
    lemma_fma_nan_relation(FloatProfile::Ordinary,a,a,c,full_fused_fma(RelaxedFmaOp::Madd,a,a,c));
}
proof fn incorrect_ordinary_invalid_nan_sign_choices_equal(fmt:FloatFormat)
    ensures positive_canonical_nan(fmt)==float_neg(positive_canonical_nan(fmt)),
{lemma_full_fma_invalid_zero_inf_ordinary_nan_sign_choices(fmt);}
proof fn incorrect_full_fma_witness_not_allowed(profile:FloatProfile,fused:bool,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits)
    requires fma_formats_match(a,b,c),
    ensures !full_relaxed_fma_allowed(profile,fused,op,a,b,c,full_relaxed_fma(profile,fused,op,a,b,c)),
{lemma_full_relaxed_fma(profile,fused,op,a,b,c);}
proof fn incorrect_full_fma_differs_from_finite(profile:FloatProfile,fused:bool,op:RelaxedFmaOp,a:FloatBits,b:FloatBits,c:FloatBits,out:FloatBits)
    requires finite_fma_supported(a,b,c),
    ensures full_relaxed_fma_allowed(profile,fused,op,a,b,c,out)!=finite_relaxed_fma_allowed(profile,fused,op,a,b,c,out),
{lemma_full_fma_finite_agrees(profile,fused,op,a,b,c,out);}
proof fn incorrect_full_deterministic_fma_flag_changes_bits(fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),float_vec_valid(c),
    ensures vec_full_relaxed_fma(FloatProfile::Deterministic,true,fmt,op,a,b,c)!=vec_full_relaxed_fma(FloatProfile::Deterministic,false,fmt,op,a,b,c),
{lemma_vec_full_fma_deterministic_ignores_choice(fmt,op,a,b,c);}
proof fn incorrect_full_fixed_fma_vector_unique_cut_differs(profile:FloatProfile,fused:bool,fmt:FloatFormat,op:RelaxedFmaOp,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,out:Seq<u8>)
    requires vec_full_relaxed_fma_allowed(profile,fused,fmt,op,a,b,c,out),
        forall |i:nat|(i+1)*float_width(fmt)<=16==>#[trigger] full_relaxed_fma_unique_cut(profile,fused,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i)),
    ensures out!=vec_full_relaxed_fma(profile,fused,fmt,op,a,b,c),
{lemma_vec_full_relaxed_fma_unique(profile,fused,fmt,op,a,b,c,out);}
}
