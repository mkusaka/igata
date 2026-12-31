//! Deliberate incorrect arithmetic and branch lowering proof controls.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

proof fn incorrect_binary_add_as_subtract()
    ensures wasm_i32_binary(Instr::I32Add, 9u32, 4u32) == Some(5u32),
{
    hide(wasm_i32_binary);
    hide(i32_binary_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_i32_binary_add(9u32, 4u32);
    assert(i32_add(9u32, 4u32) == 13u32);
}

pub open spec fn empty_store() -> Store {
    Store { memories: Seq::empty(), globals: Seq::empty() }
}

proof fn incorrect_divide_zero_returns_zero()
    ensures i32_binary_transition(Instr::I32DivU, 1u32, 0u32, empty_store())
        == Transition::Return(seq![Value::I32(0u32)], empty_store()),
{
    hide(i32_binary_transition);
    hide(eval_steps);
    hide(wasm_step);
    lemma_i32_binary_div_zero(1u32, empty_store());
}

proof fn incorrect_br_if_inverts_branch()
    ensures wasm_br_if(1u32) == Some(7u32),
{
    hide(wasm_br_if);
    lemma_wasm_br_if(1u32);
}

}
