mod wasm_simd_float_sqrt;
use vstd::prelude::*;
use wasm_simd_float_sqrt::*;
use wasm_simd_float_sqrt::wasm_float_sqrt::*;
use wasm_simd_float_sqrt::wasm_float_sqrt::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_sqrt_vector_not_total(profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures !vec_sqrt_allowed(profile,fmt,a,vec_sqrt(fmt,a)),
{lemma_vec_sqrt_total(profile,fmt,a);}
proof fn incorrect_deterministic_sqrt_lane_ambiguous(fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>,i:nat)
    requires vec_sqrt_allowed(FloatProfile::Deterministic,fmt,a,out),float_lane_valid(a,fmt,i),
    ensures float_lane(out,fmt,i)!=float_lane(vec_sqrt(fmt,a),fmt,i),
{lemma_vec_sqrt_lane_unique(FloatProfile::Deterministic,fmt,a,out,i);}
proof fn incorrect_sqrt_negative_zero_loses_sign()
    ensures float_lane(vec_sqrt(FloatFormat::F64,pack_float_values(FloatFormat::F64,|i:nat|signed_zero(FloatFormat::F64,true))),FloatFormat::F64,0)==signed_zero(FloatFormat::F64,false),
{
    let fmt=FloatFormat::F64;let z=signed_zero(fmt,true);let a=pack_float_values(fmt,|i:nat|z);
    lemma_pack_float_value(fmt,|i:nat|z,0);lemma_signed_zero_order(fmt);lemma_vec_sqrt_lane(FloatProfile::Deterministic,fmt,a,0);
}
proof fn incorrect_sqrt_negative_lane_is_numeric()
    ensures float_lane(vec_sqrt(FloatFormat::F32,pack_float_values(FloatFormat::F32,|i:nat|FloatBits::F32(0xbf80_0000))),FloatFormat::F32,0)!=positive_canonical_nan(FloatFormat::F32),
{
    let fmt=FloatFormat::F32;let v=FloatBits::F32(0xbf80_0000);let a=pack_float_values(fmt,|i:nat|v);
    assert((0xbf80_0000u32&0x8000_0000u32)!=0&&(0xbf80_0000u32&0x7fff_ffffu32)==0x3f80_0000u32)by(bit_vector);
    lemma_pack_float_value(fmt,|i:nat|v,0);lemma_vec_sqrt_lane(FloatProfile::Deterministic,fmt,a,0);
}
}
