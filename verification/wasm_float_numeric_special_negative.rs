//! Deliberately incorrect special-value and exact dyadic numeric contracts.
mod wasm_float_numeric;
use vstd::prelude::*;
use wasm_float_numeric::*;
use wasm_float_numeric::wasm_float_bits::*;
use wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {
pub open spec fn nan()->FloatBits {FloatBits::F32(0xff80_0001)}
pub open spec fn pinf()->FloatBits {FloatBits::F32(0x7f80_0000)}
pub open spec fn ninf()->FloatBits {FloatBits::F64(0xfff0_0000_0000_0000)}
pub proof fn lemma_examples()
    ensures float_nan(nan()),float_inf(pinf()),!float_sign(pinf()),float_inf(ninf()),float_sign(ninf()),
{
    assert((0xff80_0001u32&0x7fff_ffffu32)==0x7f80_0001u32
        &&(0x7f80_0000u32&0x7fff_ffffu32)==0x7f80_0000u32&&(0x7f80_0000u32&0x8000_0000u32)==0
        &&(0xfff0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x7ff0_0000_0000_0000u64
        &&(0xfff0_0000_0000_0000u64&0x8000_0000_0000_0000u64)!=0)by(bit_vector);
}
proof fn incorrect_nan_reports_overflow()
    ensures float_trunc(nan(),TruncKind{dest:ValueType::I32,signed:true,saturating:false})
        ==IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow),
{lemma_examples();lemma_trunc_special(nan(),TruncKind{dest:ValueType::I32,signed:true,saturating:false});}

proof fn incorrect_nan_saturating_reports_max()
    ensures float_trunc(nan(),TruncKind{dest:ValueType::I64,signed:false,saturating:true})
        ==IntegerConversionOutcome::Value(Value::I64(0xffff_ffff_ffff_ffff)),
{lemma_examples();lemma_trunc_special(nan(),TruncKind{dest:ValueType::I64,signed:false,saturating:true});}

proof fn incorrect_infinity_reports_nan_conversion_trap()
    ensures float_trunc(pinf(),TruncKind{dest:ValueType::I32,signed:true,saturating:false})
        ==IntegerConversionOutcome::Trap(IntegerConversionTrap::InvalidConversionToInteger),
{lemma_examples();lemma_trunc_special(pinf(),TruncKind{dest:ValueType::I32,signed:true,saturating:false});}

proof fn incorrect_negative_infinity_saturates_signed_max()
    ensures float_trunc(ninf(),TruncKind{dest:ValueType::I64,signed:true,saturating:true})
        ==IntegerConversionOutcome::Value(Value::I64(0x7fff_ffff_ffff_ffff)),
{lemma_examples();lemma_trunc_special(ninf(),TruncKind{dest:ValueType::I64,signed:true,saturating:true});}

proof fn incorrect_negative_infinity_saturates_unsigned_max()
    ensures float_trunc(ninf(),TruncKind{dest:ValueType::I64,signed:false,saturating:true})
        ==IntegerConversionOutcome::Value(Value::I64(0xffff_ffff_ffff_ffff)),
{lemma_examples();lemma_trunc_special(ninf(),TruncKind{dest:ValueType::I64,signed:false,saturating:true});}

proof fn incorrect_positive_infinity_saturates_zero()
    ensures float_trunc(pinf(),TruncKind{dest:ValueType::I32,signed:false,saturating:true})
        ==IntegerConversionOutcome::Value(Value::I32(0)),
{lemma_examples();lemma_trunc_special(pinf(),TruncKind{dest:ValueType::I32,signed:false,saturating:true});}

proof fn incorrect_unsigned_negative_finite_saturates_max()
    ensures float_trunc(FloatBits::F64(0xc3e0_0000_0000_0000),TruncKind{dest:ValueType::I64,signed:false,saturating:true})
        ==IntegerConversionOutcome::Value(Value::I64(0xffff_ffff_ffff_ffff)),
{lemma_signed_unsigned_power_boundaries64();}

proof fn incorrect_signed_zeros_have_different_numeric_value()
    ensures scaled_signed(signed_zero(FloatFormat::F32,false))!=scaled_signed(signed_zero(FloatFormat::F32,true)),
{
    let a=signed_zero(FloatFormat::F32,false);let b=signed_zero(FloatFormat::F32,true);
    lemma_signed_zero_order(FloatFormat::F32);lemma_finite_comparison_numeric_bridge(a,b);
}

proof fn incorrect_min_subnormal_underflows_in_numeric_interpretation()
    ensures scaled_magnitude(FloatBits::F64(0x1))==0,
{
    let v=FloatBits::F64(1);
    assert((1u64&0x7fff_ffff_ffff_ffffu64)==1u64)by(bit_vector);
    lemma_scaled_magnitude_nonnegative(v);
}

proof fn incorrect_negative_finite_numeric_order_uses_raw_unsigned()
    ensures scaled_signed(FloatBits::F32(0xbf00_0000))>=scaled_signed(FloatBits::F32(0)),
{
    let a=FloatBits::F32(0xbf00_0000);let b=FloatBits::F32(0);
    assert((0xbf00_0000u32&0x7fff_ffffu32)==0x3f00_0000u32&&(0xbf00_0000u32&0x8000_0000u32)!=0
        &&(0u32&0x7fff_ffffu32)==0u32)by(bit_vector);
    lemma_scaled_magnitude_nonnegative(a);lemma_scaled_magnitude_nonnegative(b);
}
}
