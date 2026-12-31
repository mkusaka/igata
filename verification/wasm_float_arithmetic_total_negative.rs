//! Incorrect totality/uniqueness/profile contracts for composed source arithmetic.
mod wasm_float_arithmetic_total;
use vstd::prelude::*;
use wasm_float_arithmetic_total::*;
use wasm_float_arithmetic_total::wasm_float_rounding::*;
use wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;

verus! {
proof fn incorrect_ordinary_arithmetic_not_total(op:FloatArithmetic,a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),
    ensures forall |out:FloatBits| !#[trigger] arithmetic_result_allowed(FloatProfile::Ordinary,op,a,b,out),
{lemma_arithmetic_total(FloatProfile::Ordinary,op,a,b);}
proof fn incorrect_deterministic_arithmetic_allows_two_results(op:FloatArithmetic,a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),
    ensures exists |x:FloatBits,y:FloatBits|x!=y&&#[trigger] arithmetic_result_allowed(FloatProfile::Deterministic,op,a,b,x)
        &&#[trigger] arithmetic_result_allowed(FloatProfile::Deterministic,op,a,b,y),
{lemma_arithmetic_total(FloatProfile::Deterministic,op,a,b);}
proof fn incorrect_non_nan_ordinary_arithmetic_allows_two_results(op:FloatArithmetic,a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),!arithmetic_nan_case(op,a,b),
    ensures exists |x:FloatBits,y:FloatBits|x!=y&&#[trigger] arithmetic_result_allowed(FloatProfile::Ordinary,op,a,b,x)
        &&#[trigger] arithmetic_result_allowed(FloatProfile::Ordinary,op,a,b,y),
{lemma_arithmetic_total(FloatProfile::Ordinary,op,a,b);}
proof fn incorrect_ordinary_nan_is_always_positive()
    ensures !arithmetic_result_allowed(FloatProfile::Ordinary,FloatArithmetic::Add,FloatBits::F32(0x7fc0_0000),FloatBits::F32(0),FloatBits::F32(0xffc0_0000)),
{
    let a=FloatBits::F32(0x7fc0_0000);let b=FloatBits::F32(0);let out=FloatBits::F32(0xffc0_0000);
    assert((0x7fc0_0000u32&0x7fff_ffffu32)==0x7fc0_0000u32&&(0xffc0_0000u32&0x7fff_ffffu32)==0x7fc0_0000u32)by(bit_vector);
    lemma_arithmetic_nan(FloatProfile::Ordinary,FloatArithmetic::Add,a,b,out);
}
proof fn incorrect_opposite_inf_add_witness_is_inf()
    ensures float_inf(arithmetic_witness(FloatArithmetic::Add,signed_infinity(FloatFormat::F64,false),signed_infinity(FloatFormat::F64,true))),
{
    let fmt=FloatFormat::F64;lemma_signed_infinity_format(fmt,false);lemma_signed_infinity_format(fmt,true);
    lemma_arithmetic_total(FloatProfile::Deterministic,FloatArithmetic::Add,signed_infinity(fmt,false),signed_infinity(fmt,true));
}
proof fn incorrect_finite_over_negative_zero_witness_is_zero()
    ensures float_zero(arithmetic_witness(FloatArithmetic::Div,small_subnormal(FloatFormat::F32,1,false),signed_zero(FloatFormat::F32,true))),
{
    let fmt=FloatFormat::F32;lemma_small_subnormal_examples(fmt,false);lemma_signed_zero_order(fmt);lemma_signed_infinity_format(fmt,true);
    lemma_scaled_magnitude_nonnegative(small_subnormal(fmt,1,false));
    lemma_arithmetic_total(FloatProfile::Ordinary,FloatArithmetic::Div,small_subnormal(fmt,1,false),signed_zero(fmt,true));
}
proof fn incorrect_negative_times_positive_zero_witness_loses_sign()
    ensures arithmetic_witness(FloatArithmetic::Mul,small_subnormal(FloatFormat::F64,1,true),signed_zero(FloatFormat::F64,false))==signed_zero(FloatFormat::F64,false),
{
    let fmt=FloatFormat::F64;let a=small_subnormal(fmt,1,true);let z=signed_zero(fmt,false);
    lemma_small_subnormal_examples(fmt,true);lemma_signed_zero_order(fmt);
    lemma_mul_finite_zero(FloatProfile::Ordinary,a,false);lemma_arithmetic_total(FloatProfile::Ordinary,FloatArithmetic::Mul,a,z);
}
}
