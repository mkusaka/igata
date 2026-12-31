//! Intentionally false table/ref get/set/size/growth source properties.
mod wasm_table_state;
use vstd::prelude::*;
use wasm_table_state::*;
use wasm_table_state::wasm_indirect_calls::*;
use wasm_table_state::wasm_indirect_calls::wasm_call_semantics::*;
use wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::*;
use wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub open spec fn sample(stack: Seq<TableOperand>) -> TableFrame {
    TableFrame { pc: 0, locals: Seq::empty(), stack, store: TableExtendedStore {
        core: ExtendedStore { core: Store { memories: Seq::empty(), globals: Seq::empty() }, data: Seq::empty(), memory_types: Seq::empty() },
        environment: TableEnvironment { tables: seq![seq![FuncRef::Func(1),FuncRef::Null,FuncRef::Func(2),FuncRef::Func(3)],
            seq![FuncRef::Func(1),FuncRef::Null]], table_types: seq![TableType { index_type: ValueType::I32,minimum: 0,maximum: Some(5) },
                TableType { index_type: ValueType::I64,minimum: 0,maximum: Some(4) }], elements: seq![seq![FuncRef::Func(2),FuncRef::Null],seq![FuncRef::Func(3)]] }
    } }
}

pub proof fn lemma_fixture_valid(s: TableFrame)
    requires s.store.environment == sample(Seq::empty()).store.environment,
    ensures typed_table_valid(s.store.environment,0,4),typed_table_valid(s.store.environment,1,4),
{
    let env=s.store.environment;
    assert forall |i: int| 0<=i<env.tables[0].len() implies ref_identity_valid(#[trigger] env.tables[0][i],4) by {
        if i==0 {} else if i==1 {} else if i==2 {} else { assert(i==3); }
    }
    assert forall |i: int| 0<=i<env.tables[1].len() implies ref_identity_valid(#[trigger] env.tables[1][i],4) by {
        if i==0 {} else { assert(i==1); }
    }
}

proof fn incorrect_ref_is_null_returns_false_for_null()
    ensures match table_state_step(sample(seq![TableOperand::Ref(FuncRef::Null)]),TableOp::RefIsNull,4,true) {
        TableTransition::Next(next) => next.stack.last()==TableOperand::Num(Value::I32(0)),
        _ => false,
    },
{
    let s=sample(seq![TableOperand::Ref(FuncRef::Null)]);
    lemma_ref_stack_ops(s,4,FuncRef::Null);
}

proof fn incorrect_table_get_oob_returns_reference()
    ensures table_state_step(sample(seq![TableOperand::Num(Value::I32(4))]),TableOp::Get(0),4,true)
        != TableTransition::Trap(TableTrapKind::OutOfBounds,sample(seq![TableOperand::Num(Value::I32(4))]).store),
{
    let s=sample(seq![TableOperand::Num(Value::I32(4))]);lemma_fixture_valid(s);
    lemma_table_get_state(s,0,4,4);
}

proof fn incorrect_table_set_changes_unrelated_entry()
    ensures match table_state_step(sample(seq![TableOperand::Num(Value::I32(0)),TableOperand::Ref(FuncRef::Func(2))]),TableOp::Set(0),4,true) {
        TableTransition::Next(next) => next.store.environment.tables[0][1]==FuncRef::Func(2),
        _ => false,
    },
{
    let s=sample(seq![TableOperand::Num(Value::I32(0)),TableOperand::Ref(FuncRef::Func(2))]);lemma_fixture_valid(s);
    lemma_table_set_state(s,0,4,0,FuncRef::Func(2));
}

pub open spec fn matching_program() -> Seq<CallFunction> {
    Seq::new(4, |i:int| CallFunction { params: Seq::empty(), extra_locals: Seq::empty(), results: Seq::empty(), code: seq![CallInstr::Core(Instr::End)] })
}

proof fn incorrect_set_then_indirect_uses_old_function()
    ensures match table_state_step(sample(seq![TableOperand::Num(Value::I32(0)),TableOperand::Ref(FuncRef::Func(2))]),TableOp::Set(0),4,true) {
        TableTransition::Next(next) => resolve_indirect(matching_program(),next.store.environment,0,Value::I32(0),
            Signature { params: Seq::empty(), results: Seq::empty() })==ResolveTarget::Function(1),
        _ => false,
    },
{
    let s=sample(seq![TableOperand::Num(Value::I32(0)),TableOperand::Ref(FuncRef::Func(2))]);lemma_fixture_valid(s);
    let p=matching_program(); let sig=Signature { params: Seq::empty(),results: Seq::empty() };
    lemma_table_set_then_resolve(p,s,0,0,FuncRef::Func(2),Value::I32(0),sig);
    assert(signature_matches(p[2],sig));
}

proof fn incorrect_table64_size_returns_i32()
    ensures match table_state_step(sample(Seq::empty()),TableOp::Size(1),4,true) {
        TableTransition::Next(next) => next.stack.last()==TableOperand::Num(Value::I32(2)),
        _ => false,
    },
{
    let s=sample(Seq::empty());lemma_fixture_valid(s);lemma_table_size_state(s,1,4);
}

pub open spec fn growth_sample() -> TableFrame { sample(seq![TableOperand::Ref(FuncRef::Func(2)),TableOperand::Num(Value::I32(1))]) }

proof fn incorrect_table_grow_returns_new_size()
    ensures match table_state_step(growth_sample(),TableOp::Grow(0),4,true) {
        TableTransition::Next(next) => next.stack.last()==TableOperand::Num(Value::I32(5)),
        _ => false,
    },
{
    let s=growth_sample();lemma_fixture_valid(s);lemma_table_grow_success(s,0,4,1,FuncRef::Func(2));
}

proof fn incorrect_table_grow_always_initializes_null()
    ensures match table_state_step(growth_sample(),TableOp::Grow(0),4,true) {
        TableTransition::Next(next) => next.store.environment.tables[0][4]==FuncRef::Null,
        _ => false,
    },
{
    let s=growth_sample();lemma_fixture_valid(s);lemma_table_grow_success(s,0,4,1,FuncRef::Func(2));
}

proof fn incorrect_resource_failure_grows_table_anyway()
    ensures match table_state_step(growth_sample(),TableOp::Grow(0),4,false) {
        TableTransition::Next(next) => next.store.environment.tables[0].len()==5,
        _ => false,
    },
{
    let s=growth_sample();lemma_fixture_valid(s);lemma_table_grow_failure(s,0,4,1,FuncRef::Func(2),false);
}

proof fn incorrect_table_grow_ignores_declared_cap()
    ensures match table_state_step(sample(seq![TableOperand::Ref(FuncRef::Null),TableOperand::Num(Value::I32(2))]),TableOp::Grow(0),4,true) {
        TableTransition::Next(next) => next.store.environment.tables[0].len()==6,
        _ => false,
    },
{
    let s=sample(seq![TableOperand::Ref(FuncRef::Null),TableOperand::Num(Value::I32(2))]);lemma_fixture_valid(s);
    lemma_table_grow_failure(s,0,4,2,FuncRef::Null,true);
}

proof fn incorrect_table64_failure_sentinel_is_i32()
    ensures match table_state_step(sample(seq![TableOperand::Ref(FuncRef::Null),TableOperand::Num(Value::I64(u64::MAX))]),TableOp::Grow(1),4,true) {
        TableTransition::Next(next) => next.stack.last()==TableOperand::Num(Value::I32(u32::MAX)),
        _ => false,
    },
{
    let s=sample(seq![TableOperand::Ref(FuncRef::Null),TableOperand::Num(Value::I64(u64::MAX))]);lemma_fixture_valid(s);
    lemma_table_grow_failure(s,1,4,u64::MAX as nat,FuncRef::Null,true);
}

}
