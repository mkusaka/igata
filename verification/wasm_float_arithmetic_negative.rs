//! Deliberately incorrect special arithmetic and finite-identity contracts.
mod wasm_float_arithmetic;
use vstd::prelude::*;
use wasm_float_arithmetic::*;
use wasm_float_arithmetic::wasm_float_rounding::*;
use wasm_float_arithmetic::wasm_float_rounding::wasm_float_numeric::*;
use wasm_float_arithmetic::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;

verus! {
pub proof fn lemma_inf_zeros(fmt:FloatFormat)
    ensures ({
        let p=signed_infinity(fmt,false);let n=signed_infinity(fmt,true);
        float_format(p)==fmt&&float_format(n)==fmt&&float_inf(p)&&float_inf(n)&&!float_sign(p)&&float_sign(n)
        &&float_zero(signed_zero(fmt,false))&&float_zero(signed_zero(fmt,true))
        &&!float_sign(signed_zero(fmt,false))&&float_sign(signed_zero(fmt,true))
    }),
{
    let p=float_from_raw(fmt,infinity_magnitude(fmt));
    match fmt{
        FloatFormat::F32=>{assert((0x7f80_0000u32&0x7fff_ffffu32)==0x7f80_0000u32&&(0x7f80_0000u32&0x8000_0000u32)==0)by(bit_vector);},
        FloatFormat::F64=>{assert((0x7ff0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x7ff0_0000_0000_0000u64&&(0x7ff0_0000_0000_0000u64&0x8000_0000_0000_0000u64)==0)by(bit_vector);},
    }
    lemma_float_sign_ops(p,p);lemma_signed_zero_order(fmt);
}
proof fn incorrect_opposite_infinities_add_to_infinity()
    ensures arithmetic_result_allowed(FloatProfile::Ordinary,FloatArithmetic::Add,signed_infinity(FloatFormat::F32,false),signed_infinity(FloatFormat::F32,true),signed_infinity(FloatFormat::F32,false)),
{
    let fmt=FloatFormat::F32;let a=signed_infinity(fmt,false);let b=signed_infinity(fmt,true);
    lemma_inf_zeros(fmt);lemma_arithmetic_nan(FloatProfile::Ordinary,FloatArithmetic::Add,a,b,a);
}
proof fn incorrect_inf_times_zero_returns_zero()
    ensures arithmetic_result_allowed(FloatProfile::Deterministic,FloatArithmetic::Mul,signed_infinity(FloatFormat::F64,false),signed_zero(FloatFormat::F64,false),signed_zero(FloatFormat::F64,false)),
{
    let fmt=FloatFormat::F64;let a=signed_infinity(fmt,false);let b=signed_zero(fmt,false);
    lemma_inf_zeros(fmt);lemma_arithmetic_nan(FloatProfile::Deterministic,FloatArithmetic::Mul,a,b,b);
}
proof fn incorrect_zero_divided_by_zero_returns_zero()
    ensures arithmetic_result_allowed(FloatProfile::Ordinary,FloatArithmetic::Div,signed_zero(FloatFormat::F64,true),signed_zero(FloatFormat::F64,false),signed_zero(FloatFormat::F64,true)),
{
    let fmt=FloatFormat::F64;let a=signed_zero(fmt,true);let b=signed_zero(fmt,false);
    lemma_inf_zeros(fmt);lemma_arithmetic_nan(FloatProfile::Ordinary,FloatArithmetic::Div,a,b,a);
}
proof fn incorrect_inf_divide_inf_returns_finite()
    ensures arithmetic_result_allowed(FloatProfile::Ordinary,FloatArithmetic::Div,signed_infinity(FloatFormat::F32,true),signed_infinity(FloatFormat::F32,true),signed_zero(FloatFormat::F32,false)),
{
    let fmt=FloatFormat::F32;let a=signed_infinity(fmt,true);let z=signed_zero(fmt,false);
    lemma_inf_zeros(fmt);lemma_arithmetic_nan(FloatProfile::Ordinary,FloatArithmetic::Div,a,a,z);
}
proof fn incorrect_add_mixed_zeros_keeps_negative()
    ensures arithmetic_result_allowed(FloatProfile::Ordinary,FloatArithmetic::Add,signed_zero(FloatFormat::F32,true),signed_zero(FloatFormat::F32,false),signed_zero(FloatFormat::F32,true)),
{
    let fmt=FloatFormat::F32;let a=signed_zero(fmt,true);
    lemma_signed_zero_order(fmt);lemma_add_zero(FloatProfile::Ordinary,a,false);
}
proof fn incorrect_nonzero_plus_zero_loses_value()
    ensures arithmetic_result_allowed(FloatProfile::Ordinary,FloatArithmetic::Add,small_subnormal(FloatFormat::F64,1,false),signed_zero(FloatFormat::F64,false),signed_zero(FloatFormat::F64,false)),
{
    let fmt=FloatFormat::F64;let a=small_subnormal(fmt,1,false);
    lemma_small_subnormal_examples(fmt,false);lemma_signed_zero_order(fmt);lemma_add_zero(FloatProfile::Ordinary,a,false);
}
proof fn incorrect_subtract_self_keeps_negative_sign()
    ensures arithmetic_result_allowed(FloatProfile::Deterministic,FloatArithmetic::Sub,small_subnormal(FloatFormat::F64,1,true),small_subnormal(FloatFormat::F64,1,true),signed_zero(FloatFormat::F64,true)),
{
    let fmt=FloatFormat::F64;let a=small_subnormal(fmt,1,true);
    lemma_small_subnormal_examples(fmt,true);lemma_signed_zero_order(fmt);lemma_sub_self(FloatProfile::Deterministic,a);
}
proof fn incorrect_multiply_zero_loses_sign()
    ensures arithmetic_result_allowed(FloatProfile::Ordinary,FloatArithmetic::Mul,small_subnormal(FloatFormat::F32,1,true),signed_zero(FloatFormat::F32,false),signed_zero(FloatFormat::F32,false)),
{
    let fmt=FloatFormat::F32;let a=small_subnormal(fmt,1,true);
    lemma_small_subnormal_examples(fmt,true);lemma_signed_zero_order(fmt);lemma_mul_finite_zero(FloatProfile::Ordinary,a,false);
}
proof fn incorrect_finite_over_negative_zero_returns_positive_inf()
    ensures arithmetic_result_allowed(FloatProfile::Ordinary,FloatArithmetic::Div,small_subnormal(FloatFormat::F32,1,false),signed_zero(FloatFormat::F32,true),signed_infinity(FloatFormat::F32,false)),
{
    let fmt=FloatFormat::F32;let a=small_subnormal(fmt,1,false);let b=signed_zero(fmt,true);let out=signed_infinity(fmt,false);
    lemma_small_subnormal_examples(fmt,false);lemma_inf_zeros(fmt);lemma_scaled_magnitude_nonnegative(a);
    lemma_div_special_non_nan(FloatProfile::Ordinary,a,b,out);
}
proof fn incorrect_finite_over_negative_inf_returns_positive_zero()
    ensures arithmetic_result_allowed(FloatProfile::Deterministic,FloatArithmetic::Div,small_subnormal(FloatFormat::F64,1,false),signed_infinity(FloatFormat::F64,true),signed_zero(FloatFormat::F64,false)),
{
    let fmt=FloatFormat::F64;let a=small_subnormal(fmt,1,false);let b=signed_infinity(fmt,true);let out=signed_zero(fmt,false);
    lemma_small_subnormal_examples(fmt,false);lemma_inf_zeros(fmt);lemma_scaled_magnitude_nonnegative(a);
    lemma_div_special_non_nan(FloatProfile::Deterministic,a,b,out);
}

}
