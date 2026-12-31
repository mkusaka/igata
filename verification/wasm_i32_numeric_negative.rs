//! Incorrect signed integer/trap/bit-operation proof controls.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

proof fn incorrect_signed_overflow_wraps()
    ensures wasm_i32_numeric(Instr::I32DivS, 0x8000_0000u32, 0xffff_ffffu32)
        == I32NumericResult::Value(0x8000_0000u32),
{
    hide(wasm_i32_numeric);
    hide(i32_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i32_numeric(Instr::I32DivS, 0x8000_0000u32, 0xffff_ffffu32);
    lemma_i32_div_rem_traps(0u32);
}

proof fn incorrect_signed_remainder_overflows()
    ensures wasm_i32_numeric(Instr::I32RemS, 0x8000_0000u32, 0xffff_ffffu32)
        == I32NumericResult::Trap(TrapKind::IntegerOverflow),
{
    hide(wasm_i32_numeric);
    hide(i32_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i32_numeric(Instr::I32RemS, 0x8000_0000u32, 0xffff_ffffu32);
    lemma_i32_div_rem_traps(0u32);
}

proof fn incorrect_signed_division_rounds_down()
    ensures wasm_i32_numeric(Instr::I32DivS, 0xffff_fff9u32, 3u32)
        == I32NumericResult::Value(0xffff_fffdu32),
{
    hide(wasm_i32_numeric);
    hide(i32_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i32_numeric(Instr::I32DivS, 0xffff_fff9u32, 3u32);
    lemma_i32_signed_examples();
}

proof fn incorrect_signed_remainder_positive()
    ensures wasm_i32_numeric(Instr::I32RemS, 0xffff_fff9u32, 3u32)
        == I32NumericResult::Value(2u32),
{
    hide(wasm_i32_numeric);
    hide(i32_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i32_numeric(Instr::I32RemS, 0xffff_fff9u32, 3u32);
    lemma_i32_signed_examples();
}

proof fn incorrect_arithmetic_shift_zero_fills()
    ensures wasm_i32_numeric(Instr::I32ShrS, 0x8000_0000u32, 1u32)
        == I32NumericResult::Value(0x4000_0000u32),
{
    hide(wasm_i32_numeric);
    hide(i32_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i32_numeric(Instr::I32ShrS, 0x8000_0000u32, 1u32);
    lemma_i32_shift_examples();
}

proof fn incorrect_shift_does_not_mask_count()
    ensures wasm_i32_numeric(Instr::I32Shl, 1u32, 32u32)
        == I32NumericResult::Value(0u32),
{
    hide(wasm_i32_numeric);
    hide(i32_numeric_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_i32_numeric(Instr::I32Shl, 1u32, 32u32);
    lemma_i32_shift_examples();
}

}
