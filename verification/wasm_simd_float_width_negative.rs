mod wasm_simd_float_width;
use vstd::prelude::*;
use wasm_simd_float_width::*;
use wasm_simd_float_width::wasm_simd_float_integral_whole::wasm_simd_float_integral::*;
use wasm_simd_float_width::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::*;
use wasm_simd_float_width::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_simd_float_width::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_width_nan_changes_format(op:WidthConversion,v:FloatBits)
    requires float_format(v)==width_src(op),float_nan(v),
    ensures float_format(width_witness(op,v))!=width_dst(op),
{lemma_width_witness_total(FloatProfile::Ordinary,op,v);}
proof fn incorrect_demote_upper_nonzero(profile:FloatProfile,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures float_lane(vec_width(WidthConversion::Demote,a),FloatFormat::F32,2)!=signed_zero(FloatFormat::F32,false)||
        float_lane(vec_width(WidthConversion::Demote,a),FloatFormat::F32,3)!=signed_zero(FloatFormat::F32,false),
{lemma_vec_demote_upper_zero(profile,a);}
proof fn incorrect_promote_low_reads_upper(profile:FloatProfile,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),
        float_lane(a,FloatFormat::F32,0)==float_lane(b,FloatFormat::F32,0),
        float_lane(a,FloatFormat::F32,1)==float_lane(b,FloatFormat::F32,1),
    ensures vec_width(WidthConversion::Promote,a)!=vec_width(WidthConversion::Promote,b),
{lemma_vec_promote_low_ignores_upper(profile,a,b);}
proof fn incorrect_deterministic_width_can_differ(op:WidthConversion,a:Seq<u8>,out:Seq<u8>)
    requires vec_width_allowed(FloatProfile::Deterministic,op,a,out),
    ensures out!=vec_width(op,a),
{lemma_vec_width_unique(FloatProfile::Deterministic,op,a,out);}
proof fn incorrect_ordinary_non_nan_width_can_differ(op:WidthConversion,a:Seq<u8>,out:Seq<u8>)
    requires vec_width_allowed(FloatProfile::Ordinary,op,a,out),
        forall |i:nat|i<2==>!float_nan(#[trigger] float_lane(a,width_src(op),i)),
    ensures out!=vec_width(op,a),
{lemma_vec_width_unique(FloatProfile::Ordinary,op,a,out);}
proof fn incorrect_finite_width_roundtrip_changes_low_bits(profile:FloatProfile,a:Seq<u8>)
    requires float_vec_valid(a),finite(float_lane(a,FloatFormat::F32,0)),finite(float_lane(a,FloatFormat::F32,1)),
    ensures vec_width(WidthConversion::Demote,vec_width(WidthConversion::Promote,a))!=vec_f32_low_zero(a),
{lemma_vec_width_finite_low_roundtrip(profile,a);}
}
