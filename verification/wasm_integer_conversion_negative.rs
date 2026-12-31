//! Negative controls for integer comparison and width conversion.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

proof fn incorrect_compare_signed_as_unsigned()
    ensures wasm_integer_compare(Instr::I32LtS, Value::I32(0xffff_ffffu32), Value::I32(0u32)) == Some(0u32),
{
    // Reuse the proved transition theorem without expanding the whole interpreter.
    hide(wasm_integer_compare);
    hide(integer_compare_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_integer_compare(Instr::I32LtS, Value::I32(0xffff_ffffu32), Value::I32(0u32));
    lemma_integer_compare_signed_unsigned_examples();
}

proof fn incorrect_i64_compare_unsigned_as_signed()
    ensures wasm_integer_compare(Instr::I64LtU, Value::I64(0xffff_ffff_ffff_ffffu64), Value::I64(0u64)) == Some(1u32),
{
    // Reuse the proved transition theorem without expanding the whole interpreter.
    hide(wasm_integer_compare);
    hide(integer_compare_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_integer_compare(Instr::I64LtU, Value::I64(0xffff_ffff_ffff_ffffu64), Value::I64(0u64));
    lemma_integer_compare_signed_unsigned_examples();
}

proof fn incorrect_i64_compare_discards_upper_bits()
    ensures wasm_integer_compare(Instr::I64Eq, Value::I64(0x0000_0001_0000_0000u64), Value::I64(0u64)) == Some(1u32),
{
    hide(wasm_integer_compare);
    hide(integer_compare_transition);
    hide(eval_steps);
    lemma_wasm_integer_compare(Instr::I64Eq, Value::I64(0x0000_0001_0000_0000u64), Value::I64(0u64));
    lemma_integer_compare_signed_unsigned_examples();
}

proof fn incorrect_i64_eqz_has_i64_result()
    ensures wasm_integer_unary(Instr::I64Eqz, Value::I64(0u64)) == Some(Value::I64(1u64)),
{
    hide(wasm_integer_unary);
    hide(integer_unary_transition);
    hide(wasm_step);
    lemma_wasm_integer_unary(Instr::I64Eqz, Value::I64(0u64));
}

proof fn incorrect_i32_wrap_uses_high_bits()
    ensures raw_slot_i32(0xffff_ffff_1234_5678u64) == 0xffff_ffffu32,
{
    lemma_raw_slot_i32(0xffff_ffff_1234_5678u64);
    assert(0xffff_ffff_1234_5678u64 as u32 == 0x1234_5678u32) by (bit_vector);
}

proof fn incorrect_signed_extension_zero_fills()
    ensures wasm_integer_unary(Instr::I64ExtendI32S, Value::I32(0x8000_0000u32)) == Some(Value::I64(0x0000_0000_8000_0000u64)),
{
    hide(wasm_integer_unary);
    hide(integer_unary_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_integer_unary(Instr::I64ExtendI32S, Value::I32(0x8000_0000u32));
    lemma_integer_width_examples();
}

proof fn incorrect_unsigned_extension_sign_fills()
    ensures wasm_integer_unary(Instr::I64ExtendI32U, Value::I32(0x8000_0000u32)) == Some(Value::I64(0xffff_ffff_8000_0000u64)),
{
    hide(wasm_integer_unary);
    hide(integer_unary_transition);
    hide(eval_steps);
    lemma_wasm_integer_unary(Instr::I64ExtendI32U, Value::I32(0x8000_0000u32));
    lemma_integer_width_examples();
}

proof fn incorrect_sign_extend8_leaves_high_bits()
    ensures wasm_integer_unary(Instr::I32Extend8S, Value::I32(0x0123_4580u32)) == Some(Value::I32(0x0123_4580u32)),
{
    hide(wasm_integer_unary);
    hide(integer_unary_transition);
    hide(wasm_step);
    lemma_wasm_integer_unary(Instr::I32Extend8S, Value::I32(0x0123_4580u32));
    lemma_integer_width_examples();
}

}
