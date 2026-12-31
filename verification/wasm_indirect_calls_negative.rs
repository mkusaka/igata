//! Intentionally false table/indirect target-selection contracts.
mod wasm_indirect_calls;
use vstd::prelude::*;
use wasm_indirect_calls::*;
use wasm_indirect_calls::wasm_call_semantics::*;
use wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::*;
use wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub open spec fn sample_program() -> Seq<CallFunction> {
    seq![CallFunction { params: Seq::empty(), extra_locals: Seq::empty(), results: seq![ValueType::I64],
        code: seq![CallInstr::Core(Instr::ExtraControl(ExtraControlOp::Nop)), CallInstr::Core(Instr::ExtraControl(ExtraControlOp::Return))] },
        CallFunction { params: seq![ValueType::I32], extra_locals: Seq::empty(), results: seq![ValueType::I64],
            code: seq![CallInstr::Core(Instr::I64Const(0)), CallInstr::Core(Instr::End)] },
        CallFunction { params: seq![ValueType::I64], extra_locals: Seq::empty(), results: seq![ValueType::I64],
            code: seq![CallInstr::Core(Instr::LocalGet(0)), CallInstr::Core(Instr::End)] }]
}

pub open spec fn sample_env() -> TableEnvironment {
    TableEnvironment { tables: seq![seq![FuncRef::Func(1), FuncRef::Null, FuncRef::Func(2), FuncRef::Func(9)], seq![FuncRef::Func(1)]],
        table_types: seq![TableType { index_type: ValueType::I32, minimum: 0, maximum: None },
            TableType { index_type: ValueType::I64, minimum: 0, maximum: None }], elements: seq![seq![FuncRef::Null]] }
}

pub open spec fn sample_signature() -> Signature {
    Signature { params: seq![ValueType::I32], results: seq![ValueType::I64] }
}

pub open spec fn sample_site(tail: bool) -> IndirectSite {
    IndirectSite { table: 0, expected: sample_signature(), tail }
}

pub open spec fn sample_state(index: Value) -> TableCallState {
    TableCallState { current: CallState { active: 0, callers: Seq::empty(), current: MemoryFrame {
        frame: Frame { pc: 0, locals: Seq::empty(), stack: seq![Value::I64(99), Value::I32(7), index],
            store: Store { memories: Seq::empty(), globals: Seq::empty() } }, data: Seq::empty(), memory_types: Seq::empty()
    } }, environment: sample_env() }
}

proof fn incorrect_out_of_bounds_is_null_reference()
    ensures resolve_indirect(sample_program(), sample_env(), 0, Value::I32(4), sample_signature())
        == ResolveTarget::Trap(TableTrapKind::NullFunction),
{
    assert(table_valid(sample_env(),0));
    lemma_indirect_traps_exact(sample_program(), sample_env(),0,Value::I32(4),4,sample_signature());
}

proof fn incorrect_null_entry_does_not_trap()
    ensures resolve_indirect(sample_program(),sample_env(),0,Value::I32(1),sample_signature())
        != ResolveTarget::Trap(TableTrapKind::NullFunction),
{
    assert(table_valid(sample_env(),0));
    lemma_indirect_traps_exact(sample_program(),sample_env(),0,Value::I32(1),1,sample_signature());
}

proof fn incorrect_same_arity_signature_is_accepted()
    ensures resolve_indirect(sample_program(),sample_env(),0,Value::I32(2),sample_signature()) == ResolveTarget::Function(2),
{
    let p = sample_program(); let env = sample_env(); let sig = sample_signature();
    assert(table_valid(env,0));
    assert(p[2].params[0] == ValueType::I64 && sig.params[0] == ValueType::I32);
    assert(!signature_matches(p[2],sig));
    lemma_indirect_traps_exact(p,env,0,Value::I32(2),2,sig);
}

proof fn incorrect_dangling_table_function_is_accepted()
    ensures resolve_indirect(sample_program(),sample_env(),0,Value::I32(3),sample_signature()) == ResolveTarget::Function(9),
{
    assert(table_valid(sample_env(),0));
    lemma_indirect_traps_exact(sample_program(),sample_env(),0,Value::I32(3),3,sample_signature());
}

proof fn incorrect_table64_index_narrows_to_32_bits()
    ensures lookup_table(sample_env(),1,Value::I64(0x1_0000_0000)) == TableLookup::Reference(FuncRef::Func(1)),
{
    assert(table_valid(sample_env(),1));
    lemma_table64_selector_no_narrowing(sample_env(),1);
}

proof fn incorrect_table32_accepts_i64_selector()
    ensures lookup_table(sample_env(),0,Value::I64(0)) == TableLookup::Reference(FuncRef::Func(1)),
{
    assert(table_valid(sample_env(),0));
    lemma_lookup_wrong_index_type(sample_env(),0,Value::I64(0));
}

proof fn incorrect_ref_is_null_inverts_i32_result()
    ensures ref_is_null(FuncRef::Null) == Value::I32(0),
{
    lemma_ref_resolve_exact(sample_program(),1,sample_signature());
}

proof fn incorrect_indirect_trap_discards_table_store()
    ensures indirect_invoke(sample_program(),sample_state(Value::I32(1)),sample_site(false))
        == TableCallTransition::TableTrap(TableTrapKind::NullFunction, TableExtendedStore {
            environment: TableEnvironment { tables: Seq::empty(), ..sample_env() },
            ..table_store(sample_state(Value::I32(1))) }),
{
    let p = sample_program(); let s = sample_state(Value::I32(1)); let site = sample_site(false);
    assert(site_valid(p,s.current,site.expected,site.tail));
    assert(signature_args_valid(remove_selector(s.current).current.frame.stack,site.expected));
    assert(table_valid(s.environment,0));
    lemma_indirect_traps_exact(p,s.environment,0,Value::I32(1),1,site.expected);
    lemma_indirect_invocation_trap(p,s,site,TableTrapKind::NullFunction);
}

}
