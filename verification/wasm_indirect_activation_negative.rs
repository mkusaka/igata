//! Intentionally false activation/typed projected-ref contracts.
mod wasm_indirect_calls;
use vstd::prelude::*;
use wasm_indirect_calls::*;
use wasm_indirect_calls::wasm_call_semantics::*;
use wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::*;
use wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub open spec fn p() -> Seq<CallFunction> {
    seq![CallFunction { params: Seq::empty(), extra_locals: Seq::empty(), results: seq![ValueType::I64],
        code: seq![CallInstr::Core(Instr::ExtraControl(ExtraControlOp::Nop)), CallInstr::Core(Instr::ExtraControl(ExtraControlOp::Return))] },
        CallFunction { params: seq![ValueType::I32], extra_locals: Seq::empty(), results: seq![ValueType::I64],
            code: seq![CallInstr::Core(Instr::I64Const(0)), CallInstr::Core(Instr::End)] },
        CallFunction { params: seq![ValueType::I64], extra_locals: Seq::empty(), results: seq![ValueType::I64],
            code: seq![CallInstr::Core(Instr::LocalGet(0)), CallInstr::Core(Instr::End)] }]
}

pub open spec fn sig() -> Signature { Signature { params: seq![ValueType::I32], results: seq![ValueType::I64] } }
pub open spec fn site(tail: bool) -> IndirectSite { IndirectSite { table: 0, expected: sig(), tail } }
pub open spec fn state(stack: Seq<Value>) -> TableCallState {
    TableCallState { current: CallState { active: 0, callers: Seq::empty(), current: MemoryFrame {
        frame: Frame { pc: 0, locals: Seq::empty(), stack, store: Store { memories: Seq::empty(), globals: Seq::empty() } },
        data: Seq::empty(), memory_types: Seq::empty()
    } }, environment: TableEnvironment { tables: seq![seq![FuncRef::Func(1)]],
        table_types: seq![TableType { index_type: ValueType::I32, minimum: 0, maximum: None }], elements: Seq::empty() } }
}

pub open spec fn index_state() -> TableCallState { state(seq![Value::I64(99),Value::I32(7),Value::I32(0)]) }
pub open spec fn ref_state() -> TableCallState { state(seq![Value::I64(99),Value::I32(7)]) }

proof fn incorrect_indirect_call_keeps_selector_in_caller_prefix()
    ensures match indirect_invoke(p(),index_state(),site(false)) {
        TableCallTransition::Next(next) => next.current.callers.last().stack_prefix.len() == 2,
        _ => false,
    },
{
    let program = p(); let s = index_state(); let call = site(false);
    assert(site_valid(program,s.current,call.expected,call.tail));
    assert(signature_args_valid(remove_selector(s.current).current.frame.stack,call.expected));
    assert(signature_matches(program[1],call.expected));
    assert(table_valid(s.environment,0));
    lemma_indirect_traps_exact(program,s.environment,0,Value::I32(0),0,call.expected);
    lemma_indirect_invocation_success(program,s,call,1);
}

proof fn incorrect_indirect_tail_increases_stack_depth()
    ensures match indirect_invoke(p(),index_state(),site(true)) {
        TableCallTransition::Next(next) => next.current.callers.len() == 1,
        _ => false,
    },
{
    let program = p(); let s = index_state(); let call = site(true);
    assert(site_valid(program,s.current,call.expected,call.tail));
    assert(signature_args_valid(remove_selector(s.current).current.frame.stack,call.expected));
    assert(signature_matches(program[1],call.expected));
    assert(table_valid(s.environment,0));
    lemma_indirect_traps_exact(program,s.environment,0,Value::I32(0),0,call.expected);
    lemma_indirect_invocation_success(program,s,call,1);
}

proof fn incorrect_ref_call_mismatch_becomes_runtime_cast_trap()
    ensures ref_invoke(p(),ref_state(),FuncRef::Func(2),sig(),false)
        == TableCallTransition::TableTrap(TableTrapKind::SignatureMismatch,table_store(ref_state())),
{
    // The explicit reference operand is already type-validated in this
    // projection; a mismatching non-null reference is an invalid state.
    let program=p(); let s=ref_state(); let expected=sig();
    assert(program[2].params[0] == ValueType::I64 && expected.params[0] == ValueType::I32);
    assert(!signature_matches(program[2],expected));
    reveal(ref_invoke);
}

proof fn incorrect_indirect_tail_accepts_mismatched_result_shape()
    ensures indirect_invoke(p(),index_state(),IndirectSite { table: 0, expected: Signature {
        params: seq![ValueType::I32], results: seq![ValueType::I32] }, tail: true }) != TableCallTransition::Invalid,
{
    let program=p(); let s=index_state(); let call=IndirectSite { table: 0, expected: Signature {
        params: seq![ValueType::I32], results: seq![ValueType::I32] }, tail: true };
    assert(active_valid(program,s.current));
    assert(call.expected.results[0] == ValueType::I32 && program[0].results[0] == ValueType::I64);
    assert(call.expected.results != program[0].results);
    lemma_indirect_tail_wrong_results(program,s,call);
}

proof fn incorrect_ref_null_does_not_trap()
    ensures ref_invoke(p(),ref_state(),FuncRef::Null,sig(),false)
        != TableCallTransition::TableTrap(TableTrapKind::NullFunction, table_store(ref_state())),
{
    let program=p(); let s=ref_state(); let expected=sig();
    assert(site_valid(program,s.current,expected,false));
    assert(signature_args_valid(s.current.current.frame.stack,expected));
    lemma_ref_invocation_null(program,s,expected,false);
}


pub open spec fn fixture_store() -> ExtendedStore {
    ExtendedStore { core: Store { memories: Seq::empty(), globals: Seq::empty() }, data: Seq::empty(), memory_types: Seq::empty() }
}

proof fn incorrect_raw_indirect_null_returns_success()
    ensures eval_table_calls(indirect_fixture_program(false),indirect_fixture_start(fixture_store(),7,1,false),3,false)
        == TableCallTransition::Returned(seq![Value::I32(7)], TableExtendedStore { core: fixture_store(), environment: indirect_fixture_env() }),
{
    lemma_indirect_fixture_full(fixture_store(),7,1,false);
}

proof fn incorrect_raw_high_bit_selector_wraps_to_valid_target()
    ensures eval_table_calls(indirect_fixture_program(false),indirect_fixture_start(fixture_store(),7,0x8000_0000,false),3,false)
        != TableCallTransition::TableTrap(TableTrapKind::OutOfBounds,
            TableExtendedStore { core: fixture_store(), environment: indirect_fixture_env() }),
{
    lemma_indirect_fixture_full(fixture_store(),7,0x8000_0000,false);
}

proof fn incorrect_raw_tail_indirect_type_mismatch_returns_success()
    ensures eval_table_calls(indirect_fixture_program(true),indirect_fixture_start(fixture_store(),7,2,true),3,false)
        == TableCallTransition::Returned(seq![Value::I32(7)], TableExtendedStore { core: fixture_store(), environment: indirect_fixture_env() }),
{
    lemma_indirect_fixture_full(fixture_store(),7,2,true);
}

proof fn incorrect_raw_indirect_returns_wrong_value()
    ensures eval_table_calls(indirect_fixture_program(false),indirect_fixture_start(fixture_store(),7,0,false),6,false)
        == TableCallTransition::Returned(seq![Value::I32(0)], TableExtendedStore { core: fixture_store(), environment: indirect_fixture_env() }),
{
    lemma_indirect_fixture_full(fixture_store(),7,0,false);
}

}
