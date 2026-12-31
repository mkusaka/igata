//! Deliberate incorrect reducer and metering controls.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

// A zero divisor is not a safe literal reduction.
proof fn incorrect_div_zero_eliminated_by_constant()
    ensures
        meter_i32_result(i32_binary_value(Instr::I32DivU, 5u32, 0u32), 10, 2, false, false)
        == meter_i32_result(apply_i32_reduction(Instr::I32DivU, SourceReduction::Constant(0u32),
                5u32, 0u32), 10, 2, false, false),
{
    assert(i32_binary_value(Instr::I32DivU, 5u32, 0u32) == None);
    assert(apply_i32_reduction(Instr::I32DivU, SourceReduction::Constant(0u32),
        5u32, 0u32) == Some(0u32));
}

// A multiply-by-two is not the multiply-by-one identity.
proof fn incorrect_mul_two_eliminated()
    ensures apply_i32_reduction(Instr::I32Mul, SourceReduction::PassLeft, 3u32, 2u32)
        == i32_binary_value(Instr::I32Mul, 3u32, 2u32),
{
    assert(i32_mul(3u32, 2u32) == 6u32);
}

// Same-slot simplification must not conflate two different source values.
proof fn incorrect_same_value_subtract()
    ensures apply_i32_reduction(Instr::I32Sub, SourceReduction::Constant(0u32), 7u32, 3u32)
        == i32_binary_value(Instr::I32Sub, 7u32, 3u32),
{
    assert(i32_sub(7u32, 3u32) == 4u32);
}

// Even an otherwise correct identity cannot reprice the original checkpoint.
proof fn incorrect_elided_checkpoint_cost()
    ensures meter_i32_result(Some(7u32), 10, 2, false, false)
        == meter_i32_result(Some(7u32), 10, 1, false, false),
{
    lemma_checkpoint_priority(10, 2);
    lemma_checkpoint_priority(10, 1);
}

}
