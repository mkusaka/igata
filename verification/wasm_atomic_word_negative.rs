//! Deliberately false atomic numeric/compare-exchange word properties.
mod wasm_atomic_semantics;
use vstd::prelude::*;
use wasm_atomic_semantics::*;
use wasm_atomic_semantics::wasm_table_state::*;
use wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

proof fn incorrect_atomic_byte_add_does_not_wrap()
    ensures atomic_rmw_word(RmwOp::Add,1,0xff,1)==256,
{ lemma_atomic_word_examples(); }

proof fn incorrect_atomic_halfword_sub_saturates()
    ensures atomic_rmw_word(RmwOp::Sub,2,0,1)==0,
{ lemma_atomic_word_examples(); }

proof fn incorrect_atomic_full_i64_add_saturates()
    ensures atomic_rmw_word(RmwOp::Add,8,u64::MAX,1)==u64::MAX,
{ lemma_atomic_word_examples(); }

proof fn incorrect_atomic_and_uses_unmasked_result()
    ensures atomic_rmw_word(RmwOp::And,1,0xaa,0x510f)==0xaa,
{ lemma_atomic_word_examples(); }

proof fn incorrect_atomic_exchange_keeps_full_operand()
    ensures atomic_rmw_word(RmwOp::Exchange,2,0xaaaa,0x12345678)==0x12345678,
{ lemma_atomic_word_examples(); }

proof fn incorrect_atomic_compare_checks_full_expected_register()
    ensures !atomic_compare_matches(1,0x82,0xffff_ff82),
{ lemma_atomic_word_examples(); }

proof fn incorrect_atomic_compare_writes_full_replacement()
    ensures atomic_compare_new_word(1,0x82,0xffff_ff82,0x1234)==0x1234,
{ lemma_atomic_word_examples(); }

proof fn incorrect_atomic_compare_mismatch_replaces_memory()
    ensures atomic_compare_new_word(1,0x82,0x83,0x1234)==0x34,
{ lemma_atomic_word_examples(); }

proof fn incorrect_atomic_byte_result_sign_extends()
    ensures atomic_result(ValueType::I32,1,0xff)==TableOperand::Num(Value::I32(u32::MAX)),
{ lemma_atomic_word_examples(); }

proof fn incorrect_atomic_i64_word_result_sign_extends()
    ensures atomic_result(ValueType::I64,4,0xffff_ffff)==TableOperand::Num(Value::I64(u64::MAX)),
{ lemma_atomic_word_examples(); }

}
