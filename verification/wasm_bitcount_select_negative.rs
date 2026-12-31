//! Deliberately incorrect bit-count and source select semantics.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

proof fn incorrect_clz_zero_is_zero()
    ensures wasm_integer_unary(Instr::I32Clz, Value::I32(0u32)) == Some(Value::I32(0u32)),
{
    lemma_wasm_integer_unary(Instr::I32Clz, Value::I32(0u32));
    lemma_bit_count_width_result();
}

proof fn incorrect_i64_ctz_has_i32_width()
    ensures wasm_integer_unary(Instr::I64Ctz, Value::I64(0u64)) == Some(Value::I32(32u32)),
{
    lemma_wasm_integer_unary(Instr::I64Ctz, Value::I64(0u64));
    lemma_bit_count_width_result();
}

proof fn incorrect_popcnt_one_is_zero()
    ensures count_set_bits(1u64, 32) == 0,
{
    lemma_bit_counts_examples();
}

proof fn incorrect_select_high_bit_is_false()
    ensures wasm_select(Value::I32(41u32), Value::I32(7u32), 0x8000_0000u32,
        Store { memories: Seq::empty(), globals: Seq::empty() })
        == Transition::Return(seq![Value::I32(7u32)], Store { memories: Seq::empty(), globals: Seq::empty() }),
{
    lemma_wasm_select(Value::I32(41u32), Value::I32(7u32), 0x8000_0000u32,
        Store { memories: Seq::empty(), globals: Seq::empty() });
}

proof fn incorrect_select_allows_mixed_widths()
    ensures wasm_select(Value::I32(41u32), Value::I64(7u64), 1u32,
        Store { memories: Seq::empty(), globals: Seq::empty() }) is Return,
{
    lemma_wasm_select(Value::I32(41u32), Value::I64(7u64), 1u32,
        Store { memories: Seq::empty(), globals: Seq::empty() });
}

}
