//! Incorrect integer/floating-width conversion results in the independent model.
mod wasm_float_conversion;
use vstd::prelude::*;
use wasm_float_conversion::*;
use wasm_float_conversion::wasm_float_rounding_total::*;
use wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::*;
use wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {
proof fn incorrect_unsigned_i64_max_overflows_to_inf32()
    ensures float_inf(int_to_float(Value::I64(u64::MAX),false,FloatFormat::F32)),
{lemma_integer_to_float_total(Value::I64(u64::MAX),false,FloatFormat::F32);}
proof fn incorrect_signed_negative_uses_positive_sign()
    ensures !float_sign(int_to_float(Value::I64(u64::MAX),true,FloatFormat::F64)),
{lemma_integer_to_float_total(Value::I64(u64::MAX),true,FloatFormat::F64);}
proof fn incorrect_unsigned_i32_high_bit_is_negative()
    ensures float_sign(int_to_float(Value::I32(0x8000_0000),false,FloatFormat::F32)),
{lemma_integer_to_float_total(Value::I32(0x8000_0000),false,FloatFormat::F32);}
proof fn incorrect_integer_zero_converts_to_negative_zero()
    ensures int_to_float(Value::I32(0),true,FloatFormat::F64)==signed_zero(FloatFormat::F64,true),
{lemma_integer_zero_positive_float(Value::I32(0),true,FloatFormat::F64);lemma_signed_zero_order(FloatFormat::F64);}
proof fn incorrect_promote_loses_negative_zero_sign()
    ensures exact_promote(signed_zero(FloatFormat::F32,true))==signed_zero(FloatFormat::F64,false),
{
    lemma_signed_zero_order(FloatFormat::F32);lemma_signed_zero_order(FloatFormat::F64);
    lemma_all_finite_promote_exact(FloatProfile::Ordinary,signed_zero(FloatFormat::F32,true));
}
proof fn incorrect_promote_flushes_small_subnormal_to_zero()
    ensures float_zero(exact_promote(FloatBits::F32(1))),
{
    let v=FloatBits::F32(1);
    assert((1u32&0x7fff_ffffu32)==1u32&&(1u32&0x8000_0000u32)==0)by(bit_vector);
    lemma_all_finite_promote_exact(FloatProfile::Ordinary,v);
    lemma_scaled_magnitude_nonnegative(v);lemma_scaled_magnitude_nonnegative(exact_promote(v));
    lemma_two_power_positive(925);
    let m=scaled_magnitude(v);let k=two_power(925);
    assert(m*k>0)by(nonlinear_arith)requires m>0,k>0;
}
proof fn incorrect_demote_promote_loses_exact_subnormal()
    ensures width_finite_result(WidthConversion::Demote,exact_promote(FloatBits::F32(1)))==FloatBits::F32(0),
{
    assert((1u32&0x7fff_ffffu32)==1u32)by(bit_vector);
    lemma_all_finite_promote_exact(FloatProfile::Deterministic,FloatBits::F32(1));
}
proof fn incorrect_demote_promote_changes_normal_significand()
    ensures width_finite_result(WidthConversion::Demote,exact_promote(FloatBits::F32(0x3fc0_0000)))==FloatBits::F32(0x3f80_0000),
{
    assert((0x3fc0_0000u32&0x7fff_ffffu32)==0x3fc0_0000u32)by(bit_vector);
    lemma_all_finite_promote_exact(FloatProfile::Ordinary,FloatBits::F32(0x3fc0_0000));
}
proof fn incorrect_width_infinity_reverses_sign()
    ensures width_result_allowed(FloatProfile::Ordinary,WidthConversion::Demote,FloatBits::F64(0xfff0_0000_0000_0000),FloatBits::F32(0x7f80_0000)),
{
    let v=FloatBits::F64(0xfff0_0000_0000_0000);let p=FloatBits::F32(0x7f80_0000);
    assert((0xfff0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x7ff0_0000_0000_0000u64&&(0xfff0_0000_0000_0000u64&0x8000_0000_0000_0000u64)!=0
        &&(0x7f80_0000u32&0x8000_0000u32)==0)by(bit_vector);
    lemma_float_sign_ops(p,p);lemma_width_special_infinity(FloatProfile::Ordinary,WidthConversion::Demote,v);
}
proof fn incorrect_deterministic_width_nan_allows_negative_canonical()
    ensures width_result_allowed(FloatProfile::Deterministic,WidthConversion::Promote,FloatBits::F32(0x7fc0_0001),FloatBits::F64(0xfff8_0000_0000_0000)),
{
    let v=FloatBits::F32(0x7fc0_0001);let out=FloatBits::F64(0xfff8_0000_0000_0000);
    assert((0x7fc0_0001u32&0x7fff_ffffu32)==0x7fc0_0001u32)by(bit_vector);
    lemma_width_special_nan(FloatProfile::Deterministic,WidthConversion::Promote,v,out);
}
}
