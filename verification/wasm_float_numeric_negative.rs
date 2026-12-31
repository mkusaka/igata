//! Deliberately incorrect finite numeric conversion contracts.
mod wasm_float_numeric;
use vstd::prelude::*;
use wasm_float_numeric::*;
use wasm_float_numeric::wasm_float_bits::*;
use wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

proof fn incorrect_negative_half32_rounds_down()
    ensures trunc_integer(FloatBits::F32(0xbf00_0000))==-1,
{lemma_negative_half_and_fraction();}

proof fn incorrect_negative_half64_rounds_down()
    ensures trunc_integer(FloatBits::F64(0xbfe0_0000_0000_0000))==-1,
{lemma_negative_half_and_fraction();}

proof fn incorrect_negative_fraction_floor_not_trunc()
    ensures trunc_integer(FloatBits::F32(0xbfc0_0000))==-2,
{lemma_negative_half_and_fraction();}

proof fn incorrect_negative_half_unsigned_traps()
    ensures float_trunc(FloatBits::F32(0xbf00_0000),TruncKind{dest:ValueType::I32,signed:false,saturating:false})
        ==IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow),
{lemma_negative_half_and_fraction();}

proof fn incorrect_signed_i32_includes_positive_power_bound()
    ensures float_trunc(FloatBits::F32(0x4f00_0000),TruncKind{dest:ValueType::I32,signed:true,saturating:false})
        ==IntegerConversionOutcome::Value(Value::I32(0x8000_0000)),
{lemma_signed_unsigned_power_boundaries32();}

proof fn incorrect_signed_i32_excludes_negative_power_bound()
    ensures float_trunc(FloatBits::F32(0xcf00_0000),TruncKind{dest:ValueType::I32,signed:true,saturating:false})
        ==IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow),
{lemma_signed_unsigned_power_boundaries32();}

proof fn incorrect_unsigned_i32_includes_two_to_32()
    ensures float_trunc(FloatBits::F32(0x4f80_0000),TruncKind{dest:ValueType::I32,signed:false,saturating:false})
        ==IntegerConversionOutcome::Value(Value::I32(0)),
{lemma_signed_unsigned_power_boundaries32();}

proof fn incorrect_signed_i32_saturating_wraps()
    ensures float_trunc(FloatBits::F32(0x4f00_0000),TruncKind{dest:ValueType::I32,signed:true,saturating:true})
        ==IntegerConversionOutcome::Value(Value::I32(0x8000_0000)),
{lemma_signed_unsigned_power_boundaries32();}

proof fn incorrect_signed_i64_includes_positive_power_bound()
    ensures float_trunc(FloatBits::F64(0x43e0_0000_0000_0000),TruncKind{dest:ValueType::I64,signed:true,saturating:false})
        ==IntegerConversionOutcome::Value(Value::I64(0x8000_0000_0000_0000)),
{lemma_signed_unsigned_power_boundaries64();}

proof fn incorrect_unsigned_i64_saturating_wraps()
    ensures float_trunc(FloatBits::F64(0x43f0_0000_0000_0000),TruncKind{dest:ValueType::I64,signed:false,saturating:true})
        ==IntegerConversionOutcome::Value(Value::I64(0)),
{lemma_signed_unsigned_power_boundaries64();}

}
