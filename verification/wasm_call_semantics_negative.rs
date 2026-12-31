//! Deliberately wrong typed direct/tail activation and return contracts.
mod wasm_call_semantics;
use vstd::prelude::*;
use wasm_call_semantics::*;
use wasm_call_semantics::wasm_memory_state::*;
use wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub open spec fn sample_store() -> ExtendedStore {
    ExtendedStore { core: Store { memories: seq![seq![7u8]], globals: seq![Global { value: Value::I32(3), mutable: true }] },
        data: seq![seq![4u8, 5u8]], memory_types: seq![MemoryType { address_type: ValueType::I32,
            page_size: PageSize::OneByte, minimum: 0, maximum: None }] }
}

pub open spec fn sample_program(tail: bool, mismatch: bool, target: nat) -> Seq<CallFunction> {
    seq![CallFunction { params: Seq::empty(), extra_locals: Seq::empty(), results: seq![ValueType::I64],
        code: seq![if tail { CallInstr::Tail(target) } else { CallInstr::Direct(target) },
            CallInstr::Core(Instr::ExtraControl(ExtraControlOp::Return)), CallInstr::Core(Instr::End)] },
        CallFunction { params: seq![ValueType::I32, ValueType::I64], extra_locals: seq![ValueType::I32, ValueType::I64],
            results: if mismatch { seq![ValueType::I32] } else { seq![ValueType::I64] },
            code: seq![CallInstr::Core(Instr::LocalGet(if mismatch { 0 } else { 1 })), CallInstr::Core(Instr::End)] }]
}

pub open spec fn sample_state_with(stack: Seq<Value>) -> CallState {
    let store = sample_store();
    CallState { active: 0, current: MemoryFrame { frame: Frame { pc: 0, locals: Seq::empty(), stack, store: store.core },
        data: store.data, memory_types: store.memory_types }, callers: Seq::empty() }
}

pub open spec fn sample_state() -> CallState {
    sample_state_with(seq![Value::I64(99), Value::I32(7), Value::I64(8)])
}

proof fn incorrect_direct_reverses_typed_arguments()
    ensures match call_step(sample_program(false, false, 1), sample_state(), false) {
        CallTransition::Next(next) => next.current.frame.locals[0] == Value::I64(8),
        _ => false,
    },
{
    let p = sample_program(false,false,1); let s = sample_state();
    assert(active_valid(p, s) && args_valid(p[1], s.current.frame.stack));
    lemma_direct_call_exact(p, s, 1);
    lemma_initialized_locals(p[1], args_for(p[1], s.current.frame.stack));
}

proof fn incorrect_direct_leaks_caller_prefix_into_callee_stack()
    ensures match call_step(sample_program(false, false, 1), sample_state(), false) {
        CallTransition::Next(next) => next.current.frame.stack.len() == 1,
        _ => false,
    },
{
    let p = sample_program(false,false,1); let s = sample_state();
    assert(active_valid(p, s) && args_valid(p[1], s.current.frame.stack));
    lemma_direct_call_exact(p, s, 1);
}

proof fn incorrect_extra_locals_start_nonzero()
    ensures match call_step(sample_program(false, false, 1), sample_state(), false) {
        CallTransition::Next(next) => next.current.frame.locals[2] == Value::I32(99),
        _ => false,
    },
{
    let p = sample_program(false,false,1); let s = sample_state();
    assert(active_valid(p, s) && args_valid(p[1], s.current.frame.stack));
    lemma_direct_call_exact(p, s, 1);
    lemma_initialized_locals(p[1], args_for(p[1], s.current.frame.stack));
}

proof fn incorrect_direct_discards_continuation()
    ensures match call_step(sample_program(false, false, 1), sample_state(), false) {
        CallTransition::Next(next) => next.callers.len() == 0,
        _ => false,
    },
{
    let p = sample_program(false,false,1); let s = sample_state();
    assert(active_valid(p, s) && args_valid(p[1], s.current.frame.stack));
    lemma_direct_call_exact(p, s, 1);
}

proof fn incorrect_call_accepts_wrong_argument_widths()
    ensures call_step(sample_program(false,false,1), sample_state_with(seq![Value::I64(99),Value::I64(7),Value::I32(8)]), false)
        != CallTransition::Invalid,
{
    let p = sample_program(false,false,1); let s = sample_state_with(seq![Value::I64(99),Value::I64(7),Value::I32(8)]);
    assert(active_valid(p, s));
    assert(args_for(p[1], s.current.frame.stack)[0] == Value::I64(7));
    assert(p[1].params[0] == ValueType::I32);
    assert(value_type(args_for(p[1], s.current.frame.stack)[0]) == ValueType::I64);
    assert(!args_valid(p[1], s.current.frame.stack)) by {
        if args_valid(p[1], s.current.frame.stack) {
            assert(typed_values(args_for(p[1], s.current.frame.stack), p[1].params));
            assert(value_type(args_for(p[1], s.current.frame.stack)[0]) == p[1].params[0]);
        }
    }
    lemma_wrong_call_args_invalid(p, s, 1);
}

proof fn incorrect_call_accepts_missing_function()
    ensures call_step(sample_program(false,false,2), sample_state(), false) != CallTransition::Invalid,
{
    let p = sample_program(false,false,2); let s = sample_state();
    assert(active_valid(p,s));
    lemma_invalid_target(p,s,2);
}

proof fn incorrect_tail_pushes_continuation()
    ensures match call_step(sample_program(true,false,1), sample_state(), false) {
        CallTransition::Next(next) => next.callers.len() == 1,
        _ => false,
    },
{
    let p = sample_program(true,false,1); let s = sample_state();
    assert(active_valid(p, s) && args_valid(p[1], s.current.frame.stack));
    assert(p[1].results =~= p[0].results);
    lemma_tail_call_exact(p,s,1);
}

proof fn incorrect_tail_retains_discarded_operand_prefix()
    ensures match call_step(sample_program(true,false,1), sample_state(), false) {
        CallTransition::Next(next) => next.current.frame.stack.len() == 1,
        _ => false,
    },
{
    let p = sample_program(true,false,1); let s = sample_state();
    assert(active_valid(p, s) && args_valid(p[1], s.current.frame.stack));
    assert(p[1].results =~= p[0].results);
    lemma_tail_call_exact(p,s,1);
}

proof fn incorrect_tail_accepts_mismatched_results()
    ensures call_step(sample_program(true,true,1), sample_state(), false) != CallTransition::Invalid,
{
    let p = sample_program(true,true,1); let s = sample_state();
    assert(active_valid(p,s));
    assert(p[1].results[0] == ValueType::I32 && p[0].results[0] == ValueType::I64);
    assert(p[1].results != p[0].results);
    lemma_tail_result_mismatch_invalid(p,s,1);
}

proof fn incorrect_wrong_return_type_accepted()
    ensures complete_return(sample_program(false,false,1), enter_call(sample_state(), 1, sample_program(false,false,1)[1], false),
        seq![Value::I32(3)], sample_store()) != CallTransition::Invalid,
{
    let p = sample_program(false,false,1); let s = enter_call(sample_state(),1,p[1],false);
    let values = seq![Value::I32(3)];
    assert(p[1].results[0] == ValueType::I64);
    assert(value_type(values[0]) == ValueType::I32);
    assert(!typed_values(values, p[1].results)) by {
        if typed_values(values, p[1].results) { assert(value_type(values[0]) == p[1].results[0]); }
    }
    lemma_wrong_return_types_invalid(p, s, seq![Value::I32(3)], sample_store());
}

}
