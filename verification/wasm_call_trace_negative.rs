//! Deliberately wrong composed call and return/trap observations.
mod wasm_call_semantics;
use vstd::prelude::*;
use wasm_call_semantics::*;
use wasm_call_semantics::wasm_memory_state::*;
use wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub open spec fn sample_effect_store() -> ExtendedStore {
    ExtendedStore { core: Store { memories: seq![seq![7u8]], globals: seq![Global { value: Value::I32(3), mutable: true }] },
        data: seq![seq![4u8,5u8]], memory_types: seq![MemoryType { address_type: ValueType::I32,
            page_size: PageSize::OneByte, minimum: 0, maximum: None }] }
}

proof fn incorrect_raw_call_returns_argument_not_retained_prefix()
    ensures eval_call_steps(setter_program(false), setter_start(sample_effect_store(), 99, 7, false), 7, false)
        == CallTransition::Returned(seq![Value::I32(7)], setter_updated_store(sample_effect_store(), 7)),
{
    lemma_setter_full_trace(sample_effect_store(),99,7,false);
}

proof fn incorrect_raw_return_rolls_back_global_write()
    ensures eval_call_steps(setter_program(false), setter_start(sample_effect_store(), 99, 7, false), 7, false)
        == CallTransition::Returned(seq![Value::I64(99)], sample_effect_store()),
{
    let store = sample_effect_store();
    lemma_setter_full_trace(store,99,7,false);
    assert(setter_updated_store(store,7).core.globals[0].value == Value::I32(7));
}

proof fn incorrect_raw_trap_rolls_back_global_write()
    ensures eval_call_steps(setter_program(true), setter_start(sample_effect_store(), 99, 7, true), 6, false)
        == CallTransition::Trap(TrapKind::Unreachable, sample_effect_store()),
{
    let store = sample_effect_store();
    lemma_setter_full_trace(store,99,7,true);
    assert(setter_updated_store(store,7).core.globals[0].value == Value::I32(7));
}

proof fn incorrect_raw_trap_becomes_success()
    ensures eval_call_steps(setter_program(true), setter_start(sample_effect_store(), 99, 7, true), 6, false)
        == CallTransition::Returned(seq![Value::I64(99)], setter_updated_store(sample_effect_store(), 7)),
{
    lemma_setter_full_trace(sample_effect_store(),99,7,true);
}

pub open spec fn multi_result_program() -> Seq<CallFunction> {
    seq![CallFunction { params: Seq::empty(), extra_locals: Seq::empty(), results: seq![ValueType::I32, ValueType::I64],
        code: seq![CallInstr::Direct(1), CallInstr::Core(Instr::ExtraControl(ExtraControlOp::Return))] },
        CallFunction { params: Seq::empty(), extra_locals: Seq::empty(), results: seq![ValueType::I32, ValueType::I64],
            code: seq![CallInstr::Core(Instr::I32Const(1)), CallInstr::Core(Instr::I64Const(2)), CallInstr::Core(Instr::End)] }]
}

pub open spec fn multi_source() -> CallState {
    let store = sample_effect_store();
    CallState { active: 0, callers: Seq::empty(), current: MemoryFrame {
        frame: Frame { pc: 0, locals: Seq::empty(), stack: seq![Value::I64(99)], store: store.core },
        data: store.data, memory_types: store.memory_types } }
}

proof fn incorrect_multivalue_return_reverses_result_order()
    ensures match complete_return(multi_result_program(), enter_call(multi_source(), 1, multi_result_program()[1], false),
        seq![Value::I32(1), Value::I64(2)], sample_effect_store()) {
        CallTransition::Next(next) => next.current.frame.stack[1] == Value::I64(2),
        _ => false,
    },
{
    let p = multi_result_program(); let s = multi_source(); let values = seq![Value::I32(1), Value::I64(2)];
    assert(active_valid(p,s) && args_valid(p[1],s.current.frame.stack));
    assert(typed_values(values,p[1].results));
    lemma_call_return_layout(p,s,1,values,sample_effect_store());
}

pub open spec fn changed_data() -> ExtendedStore {
    ExtendedStore { data: sample_effect_store().data.update(0, Seq::empty()), ..sample_effect_store() }
}

proof fn incorrect_return_restores_original_data_segments()
    ensures match complete_return(multi_result_program(), enter_call(multi_source(), 1, multi_result_program()[1], false),
        seq![Value::I32(1), Value::I64(2)], changed_data()) {
        CallTransition::Next(next) => next.current.data == sample_effect_store().data,
        _ => false,
    },
{
    let p = multi_result_program(); let s = multi_source(); let vals = seq![Value::I32(1), Value::I64(2)];
    assert(active_valid(p,s) && args_valid(p[1],s.current.frame.stack));
    assert(typed_values(vals,p[1].results));
    lemma_call_return_layout(p,s,1,vals,changed_data());
}

}
