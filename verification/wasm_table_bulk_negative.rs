//! Intentionally false nullable funcref bulk/table-element source claims.
mod wasm_table_state;
use vstd::prelude::*;
use wasm_table_state::*;
use wasm_table_state::wasm_indirect_calls::*;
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
        element_valid(s.store.environment,0,4),element_valid(s.store.environment,1,4),
{
    let env=s.store.environment;
    assert forall |i: int| 0<=i<env.tables[0].len() implies ref_identity_valid(#[trigger] env.tables[0][i],4) by {
        if i==0 {} else if i==1 {} else if i==2 {} else { assert(i==3); }
    }
    assert forall |i: int| 0<=i<env.tables[1].len() implies ref_identity_valid(#[trigger] env.tables[1][i],4) by {
        if i==0 {} else { assert(i==1); }
    }
    assert forall |i: int| 0<=i<env.elements[0].len() implies ref_identity_valid(#[trigger] env.elements[0][i],4) by {
        if i==0 {} else { assert(i==1); }
    }
    assert forall |i: int| 0<=i<env.elements[1].len() implies ref_identity_valid(#[trigger] env.elements[1][i],4) by { assert(i==0); }
}

proof fn incorrect_table_fill_changes_outside_range()
    ensures match table_state_step(sample(seq![TableOperand::Num(Value::I32(1)),TableOperand::Ref(FuncRef::Func(2)),TableOperand::Num(Value::I32(1))]),TableOp::Fill(0),4,true) {
        TableTransition::Next(next) => next.store.environment.tables[0][0]==FuncRef::Func(2),
        _ => false,
    },
{
    let s=sample(seq![TableOperand::Num(Value::I32(1)),TableOperand::Ref(FuncRef::Func(2)),TableOperand::Num(Value::I32(1))]);
    lemma_fixture_valid(s);lemma_table_fill_state(s,0,4,1,1,FuncRef::Func(2));
}

proof fn incorrect_zero_length_table_fill_ignores_bound()
    ensures table_state_step(sample(seq![TableOperand::Num(Value::I32(5)),TableOperand::Ref(FuncRef::Null),TableOperand::Num(Value::I32(0))]),TableOp::Fill(0),4,true)
        != TableTransition::Trap(TableTrapKind::OutOfBounds,sample(seq![TableOperand::Num(Value::I32(5)),TableOperand::Ref(FuncRef::Null),TableOperand::Num(Value::I32(0))]).store),
{
    let s=sample(seq![TableOperand::Num(Value::I32(5)),TableOperand::Ref(FuncRef::Null),TableOperand::Num(Value::I32(0))]);
    lemma_fixture_valid(s);lemma_table_fill_state(s,0,4,5,0,FuncRef::Null);
}

proof fn incorrect_overlapping_table_copy_smears_reference()
    ensures copy_refs(seq![FuncRef::Func(1),FuncRef::Null,FuncRef::Func(2),FuncRef::Func(3)],
        seq![FuncRef::Func(1),FuncRef::Null,FuncRef::Func(2),FuncRef::Func(3)],1,0,3)
        == Some(seq![FuncRef::Func(1),FuncRef::Func(1),FuncRef::Func(1),FuncRef::Func(1)]),
{
    lemma_copy_refs_overlap_examples();
}

proof fn incorrect_mixed_table_copy_accepts_i64_length()
    ensures table_state_step(sample(seq![TableOperand::Num(Value::I32(0)),TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I64(1))]),TableOp::Copy(0,1),4,true)
        != TableTransition::Invalid,
{
    let s=sample(seq![TableOperand::Num(Value::I32(0)),TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I64(1))]);
    lemma_fixture_valid(s);lemma_table_copy_wrong_length(s,0,1,4);
}

proof fn incorrect_table_copy_oob_trap_partially_writes()
    ensures table_state_step(sample(seq![TableOperand::Num(Value::I32(3)),TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I32(2))]),TableOp::Copy(0,1),4,true)
        == TableTransition::Trap(TableTrapKind::OutOfBounds, TableExtendedStore { environment: TableEnvironment {
            tables: sample(Seq::empty()).store.environment.tables.update(0,seq![FuncRef::Func(1),FuncRef::Null,FuncRef::Func(2),FuncRef::Func(1)]),
            ..sample(Seq::empty()).store.environment }, ..sample(Seq::empty()).store }),
{
    let s=sample(seq![TableOperand::Num(Value::I32(3)),TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I32(2))]);
    lemma_fixture_valid(s);lemma_table_copy_state(s,0,1,4,3,0,2);
}

proof fn incorrect_table64_init_accepts_i64_element_offset()
    ensures table_state_step(sample(seq![TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I32(1))]),TableOp::Init(1,0),4,true)
        != TableTransition::Invalid,
{
    let s=sample(seq![TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I32(1))]);
    lemma_fixture_valid(s);lemma_table_init_i32_operands(s,1,0,4);
}

proof fn incorrect_table_init_ignores_source_range()
    ensures table_state_step(sample(seq![TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I32(2)),TableOperand::Num(Value::I32(1))]),TableOp::Init(1,0),4,true)
        != TableTransition::Trap(TableTrapKind::OutOfBounds,sample(seq![TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I32(2)),TableOperand::Num(Value::I32(1))]).store),
{
    let s=sample(seq![TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I32(2)),TableOperand::Num(Value::I32(1))]);
    lemma_fixture_valid(s);lemma_table_init_state(s,1,0,4,0,2,1);
}

proof fn incorrect_elem_drop_clears_other_segment()
    ensures match table_state_step(sample(Seq::empty()),TableOp::ElemDrop(0),4,true) {
        TableTransition::Next(next) => next.store.environment.elements[1].len()==0,
        _ => false,
    },
{
    let s=sample(Seq::empty());lemma_fixture_valid(s);lemma_elem_drop_state(s,0,4);
}

proof fn incorrect_drop_then_nonempty_init_succeeds()
    ensures match table_state_step(sample(seq![TableOperand::Num(Value::I32(0)),TableOperand::Num(Value::I32(0)),TableOperand::Num(Value::I32(1))]),TableOp::ElemDrop(0),4,true) {
        TableTransition::Next(dropped) => table_state_step(dropped,TableOp::Init(0,0),4,true)!=TableTransition::Trap(TableTrapKind::OutOfBounds,dropped.store),
        _=>false,
    },
{
    let s=sample(seq![TableOperand::Num(Value::I32(0)),TableOperand::Num(Value::I32(0)),TableOperand::Num(Value::I32(1))]);
    lemma_fixture_valid(s);lemma_elem_drop_then_init(s,0,0,4,0,0,1);
}

proof fn incorrect_drop_then_zero_length_at_end_traps()
    ensures match table_state_step(sample(seq![TableOperand::Num(Value::I32(4)),TableOperand::Num(Value::I32(0)),TableOperand::Num(Value::I32(0))]),TableOp::ElemDrop(0),4,true) {
        TableTransition::Next(dropped) => table_state_step(dropped,TableOp::Init(0,0),4,true)==TableTransition::Trap(TableTrapKind::OutOfBounds,dropped.store),
        _=>false,
    },
{
    let s=sample(seq![TableOperand::Num(Value::I32(4)),TableOperand::Num(Value::I32(0)),TableOperand::Num(Value::I32(0))]);
    lemma_fixture_valid(s);lemma_elem_drop_then_init(s,0,0,4,4,0,0);
}

}
