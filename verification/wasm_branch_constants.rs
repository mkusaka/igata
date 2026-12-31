//! Proof-only parameterized raw br_if source fixture. The core source stays byte-identical.
use crate::wasm_semantics::*;
use vstd::prelude::*;

verus! {

pub open spec fn branch_constants_function(taken: u32, not_taken: u32) -> Function {
    Function {
        local_types: seq![ValueType::I32],
        results: seq![ValueType::I32],
        code: seq![
            Instr::I32Const(taken),
            Instr::LocalGet(0),
            Instr::BrIf(Label { target: 5, base: 0, types: seq![ValueType::I32] }),
            Instr::Drop,
            Instr::I32Const(not_taken),
            Instr::End,
        ],
    }
}

pub open spec fn branch_constants_transition(condition: u32, taken: u32, not_taken: u32, store: Store) -> Transition {
    eval_steps(
        branch_constants_function(taken, not_taken),
        Frame { pc: 0, locals: seq![Value::I32(condition)], stack: Seq::empty(), store },
        6,
    )
}

pub open spec fn wasm_br_if_constants(condition: u32, taken: u32, not_taken: u32) -> Option<u32> {
    match branch_constants_transition(condition, taken, not_taken, Store { memories: Seq::empty(), globals: Seq::empty() }) {
        Transition::Return(values, _) => if values.len() == 1 {
            match values[0] {
                Value::I32(v) => Some(v),
                _ => None,
            }
        } else { None },
        _ => None,
    }
}

pub proof fn lemma_br_if_constants_transition(condition: u32, taken: u32, not_taken: u32, store: Store)
    ensures branch_constants_transition(condition, taken, not_taken, store)
        == Transition::Return(seq![Value::I32(if condition != 0u32 { taken } else { not_taken })], store),
{
    let f = branch_constants_function(taken, not_taken);
    let s0 = Frame { pc: 0, locals: seq![Value::I32(condition)], stack: Seq::empty(), store };
    let s1 = Frame { pc: 1, stack: seq![Value::I32(taken)], ..s0 };
    let s2 = Frame { pc: 2, stack: seq![Value::I32(taken), Value::I32(condition)], ..s1 };
    assert(f.code.len() == 6);
    assert(s0.stack.push(Value::I32(taken)) =~= s1.stack);
    assert(wasm_step(f, s0) == Transition::Next(s1));
    assert(s1.stack.push(Value::I32(condition)) =~= s2.stack);
    assert(wasm_step(f, s1) == Transition::Next(s2));
    assert(s2.stack.subrange(0, 1) =~= s1.stack);
    if condition != 0u32 {
        let label = Label { target: 5, base: 0, types: seq![ValueType::I32] };
        let popped = Frame { stack: s1.stack, ..s2 };
        assert(popped.stack.subrange(0, 1) =~= s1.stack);
        assert(popped.stack.subrange(0, 0) =~= Seq::<Value>::empty());
        assert(typed_values(popped.stack.subrange(0, 1), label.types));
        lemma_branch_transfer(popped, label, f.code.len());
        assert(popped.stack.subrange(0, 0) + popped.stack.subrange(0, 1) =~= s1.stack);
        let s5 = Frame { pc: 5, stack: s1.stack, ..s2 };
        assert(wasm_step(f, s2) == Transition::Next(s5));
        assert(typed_values(s5.stack, f.results));
        assert(wasm_step(f, s5) == Transition::Return(s1.stack, store));
        assert(eval_steps(f, s5, 3) == Transition::Return(s1.stack, store));
        assert(eval_steps(f, s2, 4) == eval_steps(f, s5, 3));
    } else {
        let s3 = Frame { pc: 3, stack: s1.stack, ..s2 };
        let s4 = Frame { pc: 4, stack: Seq::empty(), ..s3 };
        let s5 = Frame { pc: 5, stack: seq![Value::I32(not_taken)], ..s4 };
        assert(wasm_step(f, s2) == Transition::Next(s3));
        assert(s3.stack.subrange(0, 0) =~= s4.stack);
        assert(wasm_step(f, s3) == Transition::Next(s4));
        assert(s4.stack.push(Value::I32(not_taken)) =~= s5.stack);
        assert(wasm_step(f, s4) == Transition::Next(s5));
        assert(typed_values(s5.stack, f.results));
        assert(wasm_step(f, s5) == Transition::Return(s5.stack, store));
        assert(eval_steps(f, s5, 1) == Transition::Return(s5.stack, store));
        assert(eval_steps(f, s4, 2) == eval_steps(f, s5, 1));
        assert(eval_steps(f, s3, 3) == eval_steps(f, s4, 2));
        assert(eval_steps(f, s2, 4) == eval_steps(f, s3, 3));
    }
    assert(eval_steps(f, s1, 5) == eval_steps(f, s2, 4));
    assert(eval_steps(f, s0, 6) == eval_steps(f, s1, 5));
}

pub proof fn lemma_wasm_br_if_constants(condition: u32, taken: u32, not_taken: u32)
    ensures wasm_br_if_constants(condition, taken, not_taken) == Some(if condition != 0u32 {taken} else {not_taken}),
{
    lemma_br_if_constants_transition(condition, taken, not_taken, Store { memories: Seq::empty(), globals: Seq::empty() });
}

pub proof fn lemma_branch_constants_fixed_fixture(condition: u32, store: Store)
    ensures branch_constants_transition(condition, 41, 7, store) == branch_transition(condition, store),
        wasm_br_if_constants(condition, 41, 7) == wasm_br_if(condition),
{
    assert(branch_constants_function(41, 7).code =~= branch_function().code);
    assert(branch_constants_function(41, 7) == branch_function());
}

}
