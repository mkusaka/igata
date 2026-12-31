//! Proof-only nullable funcref table and integer signature/indirect call
//! projection over the independently verified guest activation semantics.
//! No GC, reference subtyping, actual table/ABI/compiler mapping is claimed.
#[path = "wasm_call_semantics.rs"]
pub mod wasm_call_semantics;
use vstd::prelude::*;
use wasm_call_semantics::*;
use wasm_call_semantics::wasm_memory_state::*;
use wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub ghost enum FuncRef { Null, Func(nat) }

pub ghost struct TableType {
    pub index_type: ValueType,
    pub minimum: nat,
    pub maximum: Option<nat>,
}

pub ghost struct TableEnvironment {
    pub tables: Seq<Seq<FuncRef>>,
    pub table_types: Seq<TableType>,
    pub elements: Seq<Seq<FuncRef>>,
}

pub ghost struct Signature {
    pub params: Seq<ValueType>,
    pub results: Seq<ValueType>,
}

pub ghost enum TableTrapKind { OutOfBounds, NullFunction, SignatureMismatch }

pub ghost enum TableLookup {
    Reference(FuncRef),
    Trap(TableTrapKind),
    Invalid,
}

pub ghost enum ResolveTarget {
    Function(nat),
    Trap(TableTrapKind),
    Invalid,
}

pub ghost struct IndirectSite {
    pub table: nat,
    pub expected: Signature,
    pub tail: bool,
}

// Already resolved indirect call sites are a separate input mapping at the
// corresponding placeholder PC of the independent source program. The
// actual compiler/module-local data and type identity resolution is unproved.
pub ghost struct TableCallProgram {
    pub funcs: Seq<CallFunction>,
    pub indirect_sites: Map<(nat, nat), IndirectSite>,
}

pub ghost struct TableCallState {
    pub current: CallState,
    pub environment: TableEnvironment,
}

pub ghost struct TableExtendedStore {
    pub core: ExtendedStore,
    pub environment: TableEnvironment,
}

pub ghost enum TableCallTransition {
    Next(TableCallState),
    Returned(Seq<Value>, TableExtendedStore),
    CoreTrap(TrapKind, TableExtendedStore),
    TableTrap(TableTrapKind, TableExtendedStore),
    Invalid,
}

pub open spec fn table_store(s: TableCallState) -> TableExtendedStore {
    TableExtendedStore { core: extended_store(s.current.current), environment: s.environment }
}

pub open spec fn table_limit(ty: ValueType) -> nat {
    match ty { ValueType::I32 => 4294967295, ValueType::I64 => 18446744073709551615 }
}

pub open spec fn table_cap(decl: TableType) -> nat {
    match decl.maximum { Some(max) => max, None => table_limit(decl.index_type) }
}

pub open spec fn table_valid(env: TableEnvironment, table: nat) -> bool {
    env.tables.len() == env.table_types.len() && table < env.table_types.len()
        && env.table_types[table as int].minimum <= env.tables[table as int].len()
        && env.tables[table as int].len() <= table_cap(env.table_types[table as int])
        && table_cap(env.table_types[table as int]) <= table_limit(env.table_types[table as int].index_type)
}

pub open spec fn ref_identity_valid(r: FuncRef, function_count: nat) -> bool {
    match r { FuncRef::Null => true, FuncRef::Func(id) => id < function_count }
}

pub open spec fn ref_is_null(r: FuncRef) -> Value {
    match r { FuncRef::Null => Value::I32(1), FuncRef::Func(_) => Value::I32(0) }
}

pub open spec fn ref_func(program: Seq<CallFunction>, identity: nat) -> Option<FuncRef> {
    if identity < program.len() { Some(FuncRef::Func(identity)) } else { None }
}

pub open spec fn lookup_table(env: TableEnvironment, table: nat, index: Value) -> TableLookup {
    if !table_valid(env, table) { TableLookup::Invalid }
    else {
        match address_value(index, env.table_types[table as int].index_type) {
            Some(i) => if i < env.tables[table as int].len() { TableLookup::Reference(env.tables[table as int][i as int]) }
                else { TableLookup::Trap(TableTrapKind::OutOfBounds) },
            None => TableLookup::Invalid,
        }
    }
}

pub open spec fn signature_matches(def: CallFunction, expected: Signature) -> bool {
    def.params == expected.params && def.results == expected.results
}

// A nullable generic funcref table call performs a checked cast to the
// expected function signature before invocation; null traps on invocation.
// For this integer-only signature slice matching reduces to exact sequence
// equality, not just arity. Broader reference subtyping/recursive types are
// outside this model. A dangling function identity denotes an invalid store.
pub open spec fn resolve_ref(program: Seq<CallFunction>, reference: FuncRef, expected: Signature, checked_cast: bool) -> ResolveTarget {
    match reference {
        FuncRef::Null => ResolveTarget::Trap(TableTrapKind::NullFunction),
        FuncRef::Func(id) => if id >= program.len() { ResolveTarget::Invalid }
            else if signature_matches(program[id as int], expected) { ResolveTarget::Function(id) }
            else if checked_cast { ResolveTarget::Trap(TableTrapKind::SignatureMismatch) }
            else { ResolveTarget::Invalid },
    }
}

pub open spec fn resolve_indirect(program: Seq<CallFunction>, env: TableEnvironment, table: nat, index: Value, expected: Signature) -> ResolveTarget {
    match lookup_table(env, table, index) {
        TableLookup::Reference(r) => resolve_ref(program, r, expected, true),
        TableLookup::Trap(t) => ResolveTarget::Trap(t),
        TableLookup::Invalid => ResolveTarget::Invalid,
    }
}

pub open spec fn signature_args_valid(stack: Seq<Value>, sig: Signature) -> bool {
    sig.params.len() <= stack.len() && typed_values(stack.subrange((stack.len() - sig.params.len()) as int,
        stack.len() as int), sig.params)
}

pub open spec fn site_valid(program: Seq<CallFunction>, active: CallState, sig: Signature, tail: bool) -> bool {
    active_valid(program, active)
        && if tail { sig.results == program[active.active as int].results }
            else { active.current.frame.pc + 1 < program[active.active as int].code.len() }
}

pub open spec fn remove_selector(s: CallState) -> CallState {
    CallState { current: MemoryFrame { frame: Frame { stack: s.current.frame.stack.subrange(0,
        (s.current.frame.stack.len() - 1) as int), ..s.current.frame }, ..s.current }, ..s }
}

pub open spec fn enter_table_target(s: TableCallState, active: CallState, program: Seq<CallFunction>, target: nat, tail: bool) -> TableCallState {
    TableCallState { current: enter_call(active, target, program[target as int], tail), environment: s.environment }
}

pub open spec fn dispatch_resolved(s: TableCallState, active: CallState, program: Seq<CallFunction>, target: ResolveTarget, tail: bool) -> TableCallTransition {
    match target {
        ResolveTarget::Function(id) => TableCallTransition::Next(enter_table_target(s, active, program, id, tail)),
        ResolveTarget::Trap(trap) => TableCallTransition::TableTrap(trap, table_store(s)),
        ResolveTarget::Invalid => TableCallTransition::Invalid,
    }
}

#[verifier::opaque]
pub open spec fn indirect_invoke(program: Seq<CallFunction>, s: TableCallState, site: IndirectSite) -> TableCallTransition {
    if !site_valid(program, s.current, site.expected, site.tail) || s.current.current.frame.stack.len() == 0 {
        TableCallTransition::Invalid
    } else {
        let active = remove_selector(s.current);
        if !signature_args_valid(active.current.frame.stack, site.expected) {
            TableCallTransition::Invalid
        } else {
            dispatch_resolved(s, active, program, resolve_indirect(program, s.environment, site.table,
                s.current.current.frame.stack.last(), site.expected), site.tail)
        }
    }
}

// call_ref is a separate projected entry: the validated reference operand
// has been popped externally, so the integer stack contains only the typed
// arguments and any caller prefix. A non-null mismatching reference is an
// invalid prevalidated state (not the runtime cast trap of call_indirect).
#[verifier::opaque]
pub open spec fn ref_invoke(program: Seq<CallFunction>, s: TableCallState, reference: FuncRef, expected: Signature, tail: bool) -> TableCallTransition {
    if !site_valid(program, s.current, expected, tail) || !signature_args_valid(s.current.current.frame.stack, expected) {
        TableCallTransition::Invalid
    } else { dispatch_resolved(s, s.current, program, resolve_ref(program, reference, expected, false), tail) }
}

pub open spec fn lift_fixed_tables(s: TableCallState, inner: CallTransition) -> TableCallTransition {
    match inner {
        CallTransition::Next(next) => TableCallTransition::Next(TableCallState { current: next, ..s }),
        CallTransition::Returned(values, store) => TableCallTransition::Returned(values,
            TableExtendedStore { core: store, environment: s.environment }),
        CallTransition::Trap(kind, store) => TableCallTransition::CoreTrap(kind,
            TableExtendedStore { core: store, environment: s.environment }),
        CallTransition::Invalid => TableCallTransition::Invalid,
    }
}

#[verifier::opaque]
pub open spec fn table_call_step(program: TableCallProgram, s: TableCallState, allocation_succeeds: bool) -> TableCallTransition {
    let key = (s.current.active, s.current.current.frame.pc);
    if program.indirect_sites.contains_key(key) {
        if !active_valid(program.funcs, s.current)
            || program.funcs[s.current.active as int].code[s.current.current.frame.pc as int]
                != CallInstr::Core(Instr::ExtraControl(ExtraControlOp::Nop)) { TableCallTransition::Invalid }
        else { indirect_invoke(program.funcs, s, program.indirect_sites[key]) }
    } else { lift_fixed_tables(s, call_step(program.funcs, s.current, allocation_succeeds)) }
}

pub open spec fn eval_table_calls(program: TableCallProgram, s: TableCallState, steps: nat, allocation_succeeds: bool) -> TableCallTransition
    decreases steps,
{
    if steps == 0 { TableCallTransition::Next(s) }
    else { match table_call_step(program, s, allocation_succeeds) {
        TableCallTransition::Next(t) => eval_table_calls(program, t, (steps - 1) as nat, allocation_succeeds),
        terminal => terminal,
    } }
}

pub proof fn lemma_lookup_table(env: TableEnvironment, table: nat, index: Value, resolved: nat)
    requires table_valid(env, table), address_value(index, env.table_types[table as int].index_type) == Some(resolved),
    ensures lookup_table(env, table, index) == if resolved < env.tables[table as int].len() {
        TableLookup::Reference(env.tables[table as int][resolved as int])
    } else { TableLookup::Trap(TableTrapKind::OutOfBounds) },
{
}

pub proof fn lemma_lookup_wrong_index_type(env: TableEnvironment, table: nat, index: Value)
    requires table_valid(env, table), value_type(index) != env.table_types[table as int].index_type,
    ensures lookup_table(env, table, index) == TableLookup::Invalid,
{
}

pub proof fn lemma_table64_selector_no_narrowing(env: TableEnvironment, table: nat)
    requires table_valid(env, table), env.table_types[table as int].index_type == ValueType::I64,
        env.tables[table as int].len() <= 4294967296,
    ensures lookup_table(env, table, Value::I64(0x1_0000_0000)) == TableLookup::Trap(TableTrapKind::OutOfBounds),
{
    lemma_lookup_table(env, table, Value::I64(0x1_0000_0000), 4294967296);
}

pub proof fn lemma_ref_resolve_exact(program: Seq<CallFunction>, target: nat, expected: Signature)
    requires target < program.len(),
    ensures
        resolve_ref(program, FuncRef::Func(target), expected, true) == if signature_matches(program[target as int], expected) {
            ResolveTarget::Function(target) } else { ResolveTarget::Trap(TableTrapKind::SignatureMismatch) },
        resolve_ref(program, FuncRef::Func(target), expected, false) == if signature_matches(program[target as int], expected) {
            ResolveTarget::Function(target) } else { ResolveTarget::Invalid },
        resolve_ref(program, FuncRef::Null, expected, true) == ResolveTarget::Trap(TableTrapKind::NullFunction),
        resolve_ref(program, FuncRef::Null, expected, false) == ResolveTarget::Trap(TableTrapKind::NullFunction),
        ref_is_null(FuncRef::Func(target)) == Value::I32(0), ref_is_null(FuncRef::Null) == Value::I32(1),
        ref_func(program, target) == Some(FuncRef::Func(target)),
{
}

pub proof fn lemma_indirect_traps_exact(program: Seq<CallFunction>, env: TableEnvironment, table: nat, index: Value, resolved: nat, expected: Signature)
    requires table_valid(env, table), address_value(index, env.table_types[table as int].index_type) == Some(resolved),
    ensures
        resolved >= env.tables[table as int].len()
            ==> resolve_indirect(program, env, table, index, expected) == ResolveTarget::Trap(TableTrapKind::OutOfBounds),
        resolved < env.tables[table as int].len() && env.tables[table as int][resolved as int] == FuncRef::Null
            ==> resolve_indirect(program, env, table, index, expected) == ResolveTarget::Trap(TableTrapKind::NullFunction),
        resolved < env.tables[table as int].len() ==> match env.tables[table as int][resolved as int] {
            FuncRef::Func(id) => if id >= program.len() { resolve_indirect(program, env, table, index, expected) == ResolveTarget::Invalid }
                else if !signature_matches(program[id as int], expected) {
                    resolve_indirect(program, env, table, index, expected) == ResolveTarget::Trap(TableTrapKind::SignatureMismatch)
                } else { resolve_indirect(program, env, table, index, expected) == ResolveTarget::Function(id) },
            FuncRef::Null => true,
        },
{
    lemma_lookup_table(env, table, index, resolved);
}

pub proof fn lemma_indirect_invocation_success(program: Seq<CallFunction>, s: TableCallState, site: IndirectSite, target: nat)
    requires site_valid(program, s.current, site.expected, site.tail), s.current.current.frame.stack.len() > 0,
        signature_args_valid(remove_selector(s.current).current.frame.stack, site.expected),
        target < program.len(), signature_matches(program[target as int], site.expected),
        resolve_indirect(program, s.environment, site.table, s.current.current.frame.stack.last(), site.expected)
            == ResolveTarget::Function(target),
    ensures indirect_invoke(program, s, site) == TableCallTransition::Next(enter_table_target(s, remove_selector(s.current), program, target, site.tail)),
        ({ let next = enter_table_target(s, remove_selector(s.current), program, target, site.tail);
            table_store(next) == table_store(s) && next.current.active == target
            && next.current.current.frame.stack.len() == 0 && next.current.current.frame.pc == 0
            && typed_values(next.current.current.frame.locals, local_types(program[target as int]))
            && next.current.callers.len() == s.current.callers.len() + (if site.tail { 0nat } else { 1nat })
            && (site.tail ==> next.current.callers == s.current.callers)
            && (!site.tail ==> next.current.callers.last().stack_prefix + args_for(program[target as int],
                remove_selector(s.current).current.frame.stack) == remove_selector(s.current).current.frame.stack
                && next.current.callers.last().resume_pc == s.current.current.frame.pc + 1)
        }),
{
    reveal(indirect_invoke);
    let callee = program[target as int];
    let stack = remove_selector(s.current).current.frame.stack;
    assert(args_valid(callee, stack));
    lemma_call_arguments_split(callee, stack);
    lemma_initialized_locals(callee, args_for(callee, stack));
}

pub proof fn lemma_indirect_invocation_trap(program: Seq<CallFunction>, s: TableCallState, site: IndirectSite, trap: TableTrapKind)
    requires site_valid(program, s.current, site.expected, site.tail), s.current.current.frame.stack.len() > 0,
        signature_args_valid(remove_selector(s.current).current.frame.stack, site.expected),
        resolve_indirect(program, s.environment, site.table, s.current.current.frame.stack.last(), site.expected) == ResolveTarget::Trap(trap),
    ensures indirect_invoke(program, s, site) == TableCallTransition::TableTrap(trap, table_store(s)),
{
    reveal(indirect_invoke);
}

pub proof fn lemma_indirect_wrong_index_invalid(program: Seq<CallFunction>, s: TableCallState, site: IndirectSite)
    requires site_valid(program, s.current, site.expected, site.tail), s.current.current.frame.stack.len() > 0,
        signature_args_valid(remove_selector(s.current).current.frame.stack, site.expected),
        table_valid(s.environment, site.table),
        value_type(s.current.current.frame.stack.last()) != s.environment.table_types[site.table as int].index_type,
    ensures indirect_invoke(program, s, site) == TableCallTransition::Invalid,
{
    reveal(indirect_invoke);
    lemma_lookup_wrong_index_type(s.environment, site.table, s.current.current.frame.stack.last());
}

pub proof fn lemma_ref_invocation_success(program: Seq<CallFunction>, s: TableCallState, expected: Signature, tail: bool, target: nat)
    requires site_valid(program, s.current, expected, tail), signature_args_valid(s.current.current.frame.stack, expected),
        target < program.len(), signature_matches(program[target as int], expected),
    ensures ref_invoke(program, s, FuncRef::Func(target), expected, tail)
        == TableCallTransition::Next(enter_table_target(s, s.current, program, target, tail)),
{
    reveal(ref_invoke);
}

pub proof fn lemma_ref_invocation_null(program: Seq<CallFunction>, s: TableCallState, expected: Signature, tail: bool)
    requires site_valid(program, s.current, expected, tail), signature_args_valid(s.current.current.frame.stack, expected),
    ensures ref_invoke(program, s, FuncRef::Null, expected, tail) == TableCallTransition::TableTrap(TableTrapKind::NullFunction, table_store(s)),
{
    reveal(ref_invoke);
}

pub proof fn lemma_indirect_tail_wrong_results(program: Seq<CallFunction>, s: TableCallState, site: IndirectSite)
    requires active_valid(program, s.current), site.tail, site.expected.results != program[s.current.active as int].results,
    ensures indirect_invoke(program, s, site) == TableCallTransition::Invalid,
{
    reveal(indirect_invoke);
}

pub proof fn lemma_dispatch_indirect_site(program: TableCallProgram, s: TableCallState, site: IndirectSite)
    requires active_valid(program.funcs, s.current),
        program.indirect_sites.contains_key((s.current.active, s.current.current.frame.pc)),
        program.indirect_sites[(s.current.active, s.current.current.frame.pc)] == site,
        program.funcs[s.current.active as int].code[s.current.current.frame.pc as int]
            == CallInstr::Core(Instr::ExtraControl(ExtraControlOp::Nop)),
    ensures table_call_step(program, s, false) == indirect_invoke(program.funcs, s, site),
        table_call_step(program, s, true) == table_call_step(program, s, false),
{
    reveal(table_call_step);
}

pub proof fn lemma_dispatch_plain_call_step(program: TableCallProgram, s: TableCallState, allocation_succeeds: bool)
    requires !program.indirect_sites.contains_key((s.current.active, s.current.current.frame.pc)),
    ensures table_call_step(program, s, allocation_succeeds)
        == lift_fixed_tables(s, call_step(program.funcs, s.current, allocation_succeeds)),
{
    reveal(table_call_step);
}

pub proof fn lemma_fixed_tables_preserved(s: TableCallState, inner: CallTransition)
    ensures match lift_fixed_tables(s, inner) {
        TableCallTransition::Next(next) => next.environment == s.environment,
        TableCallTransition::Returned(_, store) | TableCallTransition::CoreTrap(_, store) => store.environment == s.environment,
        TableCallTransition::TableTrap(_, _) => false,
        TableCallTransition::Invalid => true,
    },
{
}

pub proof fn lemma_table_call_eval_concat(program: TableCallProgram, s: TableCallState, mid: TableCallState, a: nat, b: nat, allocation_succeeds: bool)
    requires eval_table_calls(program,s,a,allocation_succeeds) == TableCallTransition::Next(mid),
    ensures eval_table_calls(program,s,a+b,allocation_succeeds) == eval_table_calls(program,mid,b,allocation_succeeds),
    decreases a,
{
    if a > 0 {
        match table_call_step(program,s,allocation_succeeds) {
            TableCallTransition::Next(t) => lemma_table_call_eval_concat(program,t,mid,(a-1) as nat,b,allocation_succeeds),
            _ => {},
        }
    }
}


pub proof fn lemma_table_plain_local_get(program: TableCallProgram, s: TableCallState, index: nat)
    requires active_valid(program.funcs, s.current), index < s.current.current.frame.locals.len(),
        !program.indirect_sites.contains_key((s.current.active, s.current.current.frame.pc)),
        program.funcs[s.current.active as int].code[s.current.current.frame.pc as int] == CallInstr::Core(Instr::LocalGet(index)),
    ensures table_call_step(program, s, false) == TableCallTransition::Next(TableCallState {
        current: CallState { current: MemoryFrame { frame: Frame { pc: s.current.current.frame.pc + 1,
            stack: s.current.current.frame.stack.push(s.current.current.frame.locals[index as int]), ..s.current.current.frame },
            ..s.current.current }, ..s.current }, ..s }),
{
    lemma_dispatch_plain_call_step(program,s,false);
    lemma_call_local_get(program.funcs,s.current,index);
}

pub proof fn lemma_table_plain_end(program: TableCallProgram, s: TableCallState)
    requires active_valid(program.funcs,s.current),
        !program.indirect_sites.contains_key((s.current.active,s.current.current.frame.pc)),
        typed_values(s.current.current.frame.stack, program.funcs[s.current.active as int].results),
        program.funcs[s.current.active as int].code[s.current.current.frame.pc as int] == CallInstr::Core(Instr::End),
    ensures table_call_step(program,s,false) == lift_fixed_tables(s, complete_return(program.funcs,s.current,
        s.current.current.frame.stack,extended_store(s.current.current))),
{
    lemma_dispatch_plain_call_step(program,s,false);
    lemma_call_end(program.funcs,s.current);
}

// Exact integer-only raw source fixture: table[0] has the matching identity
// function, table[1] null, table[2] a same-arity function with a mismatching
// i64 parameter type. Other unsigned selectors are out of bounds.
pub open spec fn indirect_fixture_site(tail: bool) -> IndirectSite {
    IndirectSite { table: 0, expected: Signature { params: seq![ValueType::I32], results: seq![ValueType::I32] }, tail }
}

pub open spec fn indirect_fixture_program(tail: bool) -> TableCallProgram {
    TableCallProgram { funcs: seq![CallFunction { params: seq![ValueType::I32, ValueType::I32],
        extra_locals: Seq::empty(), results: seq![ValueType::I32],
        code: seq![CallInstr::Core(Instr::LocalGet(0)), CallInstr::Core(Instr::LocalGet(1)),
            CallInstr::Core(Instr::ExtraControl(ExtraControlOp::Nop)), CallInstr::Core(Instr::End)] },
        CallFunction { params: seq![ValueType::I32], extra_locals: Seq::empty(), results: seq![ValueType::I32],
            code: seq![CallInstr::Core(Instr::LocalGet(0)), CallInstr::Core(Instr::End)] },
        CallFunction { params: seq![ValueType::I64], extra_locals: Seq::empty(), results: seq![ValueType::I32],
            code: seq![CallInstr::Core(Instr::I32Const(0)), CallInstr::Core(Instr::End)] }],
        indirect_sites: Map::empty().insert((0nat, 2nat), indirect_fixture_site(tail)) }
}

pub open spec fn indirect_fixture_env() -> TableEnvironment {
    TableEnvironment { tables: seq![seq![FuncRef::Func(1), FuncRef::Null, FuncRef::Func(2)]],
        table_types: seq![TableType { index_type: ValueType::I32, minimum: 0, maximum: None }], elements: Seq::empty() }
}

pub open spec fn indirect_fixture_start(store: ExtendedStore, input: u32, selector: u32, tail: bool) -> TableCallState {
    TableCallState { current: CallState { active: 0, callers: Seq::empty(),
        current: new_activation(indirect_fixture_program(tail).funcs[0], seq![Value::I32(input),Value::I32(selector)], store) },
        environment: indirect_fixture_env() }
}

pub open spec fn indirect_fixture_before_site(store: ExtendedStore, input: u32, selector: u32, tail: bool) -> TableCallState {
    let s = indirect_fixture_start(store,input,selector,tail);
    TableCallState { current: CallState { current: MemoryFrame { frame: Frame { pc: 2,
        stack: seq![Value::I32(input),Value::I32(selector)], ..s.current.current.frame }, ..s.current.current }, ..s.current }, ..s }
}

pub open spec fn indirect_fixture_entered(store: ExtendedStore, input: u32, tail: bool) -> TableCallState {
    let s = indirect_fixture_before_site(store,input,0,tail);
    enter_table_target(s,remove_selector(s.current),indirect_fixture_program(tail).funcs,1,tail)
}

pub open spec fn indirect_fixture_trap(selector: u32) -> TableTrapKind {
    if selector == 1 { TableTrapKind::NullFunction }
    else if selector == 2 { TableTrapKind::SignatureMismatch }
    else { TableTrapKind::OutOfBounds }
}

pub proof fn lemma_indirect_fixture_prefix(store: ExtendedStore,input: u32,selector: u32,tail: bool)
    ensures eval_table_calls(indirect_fixture_program(tail),indirect_fixture_start(store,input,selector,tail),2,false)
        == TableCallTransition::Next(indirect_fixture_before_site(store,input,selector,tail)),
{
    let p=indirect_fixture_program(tail);
    let s=indirect_fixture_start(store,input,selector,tail);
    let one=TableCallState { current: CallState { current: MemoryFrame { frame: Frame { pc: 1,
        stack: seq![Value::I32(input)], ..s.current.current.frame }, ..s.current.current }, ..s.current }, ..s };
    let two=indirect_fixture_before_site(store,input,selector,tail);
    assert(s.current.current.frame.locals =~= seq![Value::I32(input),Value::I32(selector)]);
    assert(active_valid(p.funcs,s.current));
    lemma_table_plain_local_get(p,s,0);
    assert(table_call_step(p,s,false) == TableCallTransition::Next(one));
    assert(active_valid(p.funcs,one.current));
    lemma_table_plain_local_get(p,one,1);
    assert(one.current.current.frame.stack.push(Value::I32(selector)) =~= two.current.current.frame.stack);
    assert(table_call_step(p,one,false) == TableCallTransition::Next(two));
    reveal_with_fuel(eval_table_calls,3);
}

pub proof fn lemma_indirect_fixture_select(store: ExtendedStore,input: u32,selector: u32,tail: bool)
    ensures table_call_step(indirect_fixture_program(tail),indirect_fixture_before_site(store,input,selector,tail),false)
        == if selector == 0 { TableCallTransition::Next(indirect_fixture_entered(store,input,tail)) }
            else { TableCallTransition::TableTrap(indirect_fixture_trap(selector),
                TableExtendedStore { core: store, environment: indirect_fixture_env() }) },
{
    let p=indirect_fixture_program(tail);
    let s=indirect_fixture_before_site(store,input,selector,tail);
    let site=indirect_fixture_site(tail);
    assert(s.current.current.frame.locals =~= seq![Value::I32(input),Value::I32(selector)]);
    assert(active_valid(p.funcs,s.current));
    assert(p.indirect_sites[(0nat,2nat)] == site);
    lemma_dispatch_indirect_site(p,s,site);
    assert(site_valid(p.funcs,s.current,site.expected,site.tail));
    assert(signature_args_valid(remove_selector(s.current).current.frame.stack,site.expected));
    assert(table_valid(s.environment,0));
    lemma_indirect_traps_exact(p.funcs,s.environment,0,Value::I32(selector),selector as nat,site.expected);
    if selector == 0 {
        assert(signature_matches(p.funcs[1],site.expected));
        lemma_indirect_invocation_success(p.funcs,s,site,1);
    } else {
        if selector == 2 {
            assert(p.funcs[2].params[0] == ValueType::I64 && site.expected.params[0] == ValueType::I32);
            assert(!signature_matches(p.funcs[2],site.expected));
        }
        lemma_indirect_invocation_trap(p.funcs,s,site,indirect_fixture_trap(selector));
    }
}

pub proof fn lemma_indirect_fixture_finish(store: ExtendedStore,input: u32,tail: bool)
    ensures eval_table_calls(indirect_fixture_program(tail),indirect_fixture_entered(store,input,tail),
        if tail { 2nat } else { 3nat },false) == TableCallTransition::Returned(seq![Value::I32(input)],
            TableExtendedStore { core: store, environment: indirect_fixture_env() }),
{
    let p=indirect_fixture_program(tail); let s=indirect_fixture_entered(store,input,tail);
    let one=TableCallState { current: CallState { current: MemoryFrame { frame: Frame { pc: 1,
        stack: seq![Value::I32(input)], ..s.current.current.frame }, ..s.current.current }, ..s.current }, ..s };
    assert(s.current.current.frame.locals =~= seq![Value::I32(input)]);
    assert(active_valid(p.funcs,s.current));
    lemma_table_plain_local_get(p,s,0);
    assert(table_call_step(p,s,false) == TableCallTransition::Next(one));
    assert(active_valid(p.funcs,one.current));
    lemma_table_plain_end(p,one);
    if tail {
        assert(one.current.callers.len() == 0);
        lemma_return_to_top(p.funcs,one.current,one.current.current.frame.stack,store);
    } else {
        let c=one.current.callers.last();
        assert(one.current.callers.len() == 1);
        assert(continuation_valid(p.funcs,c,p.funcs[1].results));
        lemma_return_to_caller(p.funcs,one.current,one.current.current.frame.stack,store);
        let next=TableCallState { current: restore_caller(one.current,c,one.current.current.frame.stack,store), ..one };
        assert(table_call_step(p,one,false) == TableCallTransition::Next(next));
        assert(next.current.current.frame.stack =~= seq![Value::I32(input)]);
        assert(next.current.callers.len() == 0);
        lemma_table_plain_end(p,next);
        lemma_return_to_top(p.funcs,next.current,next.current.current.frame.stack,store);
    }
    reveal_with_fuel(eval_table_calls,4);
}

pub proof fn lemma_indirect_fixture_full(store: ExtendedStore,input: u32,selector: u32,tail: bool)
    ensures eval_table_calls(indirect_fixture_program(tail),indirect_fixture_start(store,input,selector,tail),
        if selector == 0 { if tail { 5nat } else { 6nat } } else { 3nat },false)
        == if selector == 0 { TableCallTransition::Returned(seq![Value::I32(input)],
            TableExtendedStore { core: store, environment: indirect_fixture_env() }) }
        else { TableCallTransition::TableTrap(indirect_fixture_trap(selector),
            TableExtendedStore { core: store, environment: indirect_fixture_env() }) },
{
    let p=indirect_fixture_program(tail); let start=indirect_fixture_start(store,input,selector,tail);
    let before=indirect_fixture_before_site(store,input,selector,tail);
    lemma_indirect_fixture_prefix(store,input,selector,tail);
    lemma_indirect_fixture_select(store,input,selector,tail);
    reveal_with_fuel(eval_table_calls,2);
    if selector == 0 {
        let entered=indirect_fixture_entered(store,input,tail);
        lemma_indirect_fixture_finish(store,input,tail);
        assert(eval_table_calls(p,before,1,false) == TableCallTransition::Next(entered));
        let remain=if tail { 2nat } else { 3nat };
        lemma_table_call_eval_concat(p,before,entered,1,remain,false);
        lemma_table_call_eval_concat(p,start,before,2,1+remain,false);
    } else {
        lemma_table_call_eval_concat(p,start,before,2,1,false);
    }
}

}
