//! Incorrect full-width i64 integer/trap/bit-operation proof controls.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

proof fn incorrect_signed_overflow_wraps()
    ensures wasm_i64_numeric(Instr::I64DivS, 0x8000_0000_0000_0000u64, 0xffff_ffff_ffff_ffffu64)
        == I64NumericResult::Value(0x8000_0000_0000_0000u64),
{
    hide(wasm_i64_numeric);
    hide(i64_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i64_numeric(Instr::I64DivS, 0x8000_0000_0000_0000u64, 0xffff_ffff_ffff_ffffu64);
    lemma_i64_div_rem_traps(0u64);
}

proof fn incorrect_signed_remainder_overflows()
    ensures wasm_i64_numeric(Instr::I64RemS, 0x8000_0000_0000_0000u64, 0xffff_ffff_ffff_ffffu64)
        == I64NumericResult::Trap(TrapKind::IntegerOverflow),
{
    hide(wasm_i64_numeric);
    hide(i64_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i64_numeric(Instr::I64RemS, 0x8000_0000_0000_0000u64, 0xffff_ffff_ffff_ffffu64);
    lemma_i64_div_rem_traps(0u64);
}

proof fn incorrect_signed_division_rounds_down()
    ensures wasm_i64_numeric(Instr::I64DivS, 0xffff_ffff_ffff_fff9u64, 3u64)
        == I64NumericResult::Value(0xffff_ffff_ffff_fffdu64),
{
    hide(wasm_i64_numeric);
    hide(i64_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i64_numeric(Instr::I64DivS, 0xffff_ffff_ffff_fff9u64, 3u64);
    lemma_i64_signed_examples();
}

proof fn incorrect_signed_remainder_positive()
    ensures wasm_i64_numeric(Instr::I64RemS, 0xffff_ffff_ffff_fff9u64, 3u64)
        == I64NumericResult::Value(2u64),
{
    hide(wasm_i64_numeric);
    hide(i64_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i64_numeric(Instr::I64RemS, 0xffff_ffff_ffff_fff9u64, 3u64);
    lemma_i64_signed_examples();
}

proof fn incorrect_arithmetic_shift_zero_fills()
    ensures wasm_i64_numeric(Instr::I64ShrS, 0x8000_0000_0000_0000u64, 1u64)
        == I64NumericResult::Value(0x4000_0000_0000_0000u64),
{
    hide(wasm_i64_numeric);
    hide(i64_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i64_numeric(Instr::I64ShrS, 0x8000_0000_0000_0000u64, 1u64);
    lemma_i64_shift_examples();
}

proof fn incorrect_shift_does_not_mask_count()
    ensures wasm_i64_numeric(Instr::I64Shl, 1u64, 64u64)
        == I64NumericResult::Value(0u64),
{
    hide(wasm_i64_numeric);
    hide(i64_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i64_numeric(Instr::I64Shl, 1u64, 64u64);
    lemma_i64_shift_examples();
}

proof fn incorrect_i64_add_does_not_wrap()
    ensures wasm_i64_numeric(Instr::I64Add, 0xffff_ffff_ffff_ffffu64, 1u64)
        == I64NumericResult::Value(0xffff_ffff_ffff_ffffu64),
{
    hide(wasm_i64_numeric);
    hide(i64_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i64_numeric(Instr::I64Add, 0xffff_ffff_ffff_ffffu64, 1u64);
    lemma_i64_wraps_and_div_zero();
}

proof fn incorrect_i64_add_narrows_to_i32()
    ensures wasm_i64_numeric(Instr::I64Add, 0x0000_0001_0000_0000u64, 1u64)
        == I64NumericResult::Value(1u64),
{
    hide(wasm_i64_numeric);
    hide(i64_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i64_numeric(Instr::I64Add, 0x0000_0001_0000_0000u64, 1u64);
}

}
