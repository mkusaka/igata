//! Deliberately incorrect parameterized branch outcomes.
mod wasm_semantics;
mod wasm_branch_constants;
use vstd::prelude::*;
use wasm_branch_constants::*;
use wasm_semantics::*;

verus! {

proof fn incorrect_parameter_branch_reverses_choice()
    ensures wasm_br_if_constants(0, 1, 2) == Some(1),
{
    lemma_wasm_br_if_constants(0, 1, 2);
}

proof fn incorrect_parameter_branch_uses_signed_positive_test()
    ensures wasm_br_if_constants(0x8000_0000, 0, u32::MAX) == Some(u32::MAX),
{
    lemma_wasm_br_if_constants(0x8000_0000, 0, u32::MAX);
}

proof fn incorrect_parameter_branch_ignores_literals()
    ensures wasm_br_if_constants(1, 0xdead_beef, 0) == Some(41),
{
    lemma_wasm_br_if_constants(1, 0xdead_beef, 0);
}

proof fn incorrect_parameter_branch_mutates_store()
    ensures branch_constants_transition(1, 11, 22, Store { memories: seq![seq![9u8]], globals: Seq::empty() })
        == Transition::Return(seq![Value::I32(11)], Store { memories: seq![seq![0u8]], globals: Seq::empty() }),
{
    lemma_br_if_constants_transition(1, 11, 22, Store { memories: seq![seq![9u8]], globals: Seq::empty() });
}

}
