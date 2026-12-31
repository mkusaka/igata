//! Deliberately incorrect f32/f64 sign/bit, comparison and signed-zero contracts.
mod wasm_float_bits;
use vstd::prelude::*;
use wasm_float_bits::*;
use wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

proof fn incorrect_abs_canonicalizes_nan_payload()
    ensures float_abs(FloatBits::F32(0xff80_0001))==FloatBits::F32(0x7fc0_0000),
{
    lemma_float_sign_ops(FloatBits::F32(0xff80_0001),FloatBits::F32(0xff80_0001));
    assert((0xff80_0001u32 & 0x7fff_ffffu32)==0x7f80_0001u32) by(bit_vector);
}

proof fn incorrect_neg_preserves_positive_zero_sign()
    ensures float_neg(FloatBits::F64(0))==FloatBits::F64(0),
{
    lemma_float_sign_ops(FloatBits::F64(0),FloatBits::F64(0));
    assert((0u64 ^ 0x8000_0000_0000_0000u64)==0x8000_0000_0000_0000u64) by(bit_vector);
}

proof fn incorrect_copysign_uses_original_sign()
    ensures float_copy_sign(FloatBits::F64(0x3ff0_0000_0000_0000),FloatBits::F64(0x8000_0000_0000_0000))==Some(FloatBits::F64(0x3ff0_0000_0000_0000)),
{
    let a=FloatBits::F64(0x3ff0_0000_0000_0000);let b=FloatBits::F64(0x8000_0000_0000_0000);
    lemma_float_sign_ops(a,b);
    assert(((0x3ff0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)|(0x8000_0000_0000_0000u64&0x8000_0000_0000_0000u64))==0xbff0_0000_0000_0000u64) by(bit_vector);
}

proof fn incorrect_reinterpret_replaces_nan_bits()
    ensures float_reinterpret_to_int(FloatBits::F32(0x7fc1_2345))==Value::I32(0x7fc0_0000),
{ lemma_float_raw_roundtrip(FloatBits::F32(0x7fc1_2345)); }

proof fn incorrect_nan_compares_equal_to_itself()
    ensures float_compare(FloatCompare::Eq,FloatBits::F64(0x7ff8_0000_0000_0001),FloatBits::F64(0x7ff8_0000_0000_0001))==Some(1),
{
    let v=FloatBits::F64(0x7ff8_0000_0000_0001);
    assert((0x7ff8_0000_0000_0001u64&0x7fff_ffff_ffff_ffffu64)==0x7ff8_0000_0000_0001u64) by(bit_vector);
    lemma_float_compare_nan(v,v);
}

proof fn incorrect_nan_not_equal_is_false()
    ensures float_compare(FloatCompare::Ne,FloatBits::F32(0x7f80_0001),FloatBits::F32(0))==Some(0),
{
    let v=FloatBits::F32(0x7f80_0001);
    assert((0x7f80_0001u32&0x7fff_ffffu32)==0x7f80_0001u32) by(bit_vector);
    lemma_float_compare_nan(v,FloatBits::F32(0));
}

proof fn incorrect_signed_zeros_compare_unequal()
    ensures float_compare(FloatCompare::Eq,signed_zero(FloatFormat::F32,false),signed_zero(FloatFormat::F32,true))==Some(0),
{ lemma_signed_zero_order(FloatFormat::F32); }

proof fn incorrect_signed_zero_is_strictly_ordered()
    ensures float_compare(FloatCompare::Lt,signed_zero(FloatFormat::F64,false),signed_zero(FloatFormat::F64,true))==Some(1),
{ lemma_signed_zero_order(FloatFormat::F64); }

proof fn incorrect_min_mixed_zero_chooses_positive()
    ensures non_nan_minmax(FloatMinMax::Min,signed_zero(FloatFormat::F32,false),signed_zero(FloatFormat::F32,true))==Some(signed_zero(FloatFormat::F32,false)),
{ lemma_signed_zero_order(FloatFormat::F32); }

proof fn incorrect_max_mixed_zero_chooses_negative()
    ensures non_nan_minmax(FloatMinMax::Max,signed_zero(FloatFormat::F64,false),signed_zero(FloatFormat::F64,true))==Some(signed_zero(FloatFormat::F64,true)),
{ lemma_signed_zero_order(FloatFormat::F64); }

}
