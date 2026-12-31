//! Proof-only integer call/return activation stack over the independent
//! memory+core source semantics; not actual compiler, host or native ABI.
#[path = "wasm_memory_state.rs"]
pub mod wasm_memory_state;
use vstd::prelude::*;
use wasm_memory_state::*;
use wasm_memory_state::wasm_semantics::*;

verus! {

pub ghost enum CallInstr {
    Core(Instr),
    Memory(MemoryOp),
    Direct(nat),     // resolved function identity
    Tail(nat),       // resolved return_call identity
}

pub ghost struct CallFunction {
    pub params: Seq<ValueType>,
    pub extra_locals: Seq<ValueType>,
    pub results: Seq<ValueType>,
    pub code: Seq<CallInstr>,
}

pub ghost struct Continuation {
    pub caller: nat,
    pub resume_pc: nat,
    pub locals: Seq<Value>,
    pub stack_prefix: Seq<Value>,
    pub result_types: Seq<ValueType>,
}

pub ghost struct CallState {
    pub active: nat,
    pub current: MemoryFrame,
    // Only the current activation contains the shared abstract store. A
    // continuation saves control, parameters/locals and operand prefix, NOT
    // an old copy of the store: callee effects survive a return or trap.
    pub callers: Seq<Continuation>,
}

pub ghost enum CallTransition {
    Next(CallState),
    Returned(Seq<Value>, ExtendedStore),
    Trap(TrapKind, ExtendedStore),
    Invalid,
}

pub open spec fn zero_value(ty: ValueType) -> Value {
    match ty { ValueType::I32 => Value::I32(0), ValueType::I64 => Value::I64(0) }
}

pub open spec fn initialized_locals(def: CallFunction, args: Seq<Value>) -> Seq<Value> {
    args + Seq::new(def.extra_locals.len(), |i: int| zero_value(def.extra_locals[i]))
}

pub open spec fn local_types(def: CallFunction) -> Seq<ValueType> { def.params + def.extra_locals }

// The placeholder non-core instruction is used only for the already validated
// CFG length and label PCs when stepping a Core instruction. Non-core positions
// are dispatched by call_step itself and never executed as the placeholders.
// Construction of those validated labels from original Wasm is a separate task.
pub open spec fn project_core(def: CallFunction) -> Function {
    Function { code: Seq::new(def.code.len(), |i: int| match def.code[i] {
        CallInstr::Core(op) => op,
        _ => Instr::ExtraControl(ExtraControlOp::Nop),
    }), local_types: local_types(def), results: def.results }
}

pub open spec fn new_activation(def: CallFunction, args: Seq<Value>, store: ExtendedStore) -> MemoryFrame {
    MemoryFrame { frame: Frame { pc: 0, stack: Seq::empty(), locals: initialized_locals(def, args),
        store: store.core }, data: store.data, memory_types: store.memory_types }
}

pub open spec fn active_valid(program: Seq<CallFunction>, s: CallState) -> bool {
    s.active < program.len() && s.current.frame.pc < program[s.active as int].code.len()
        && typed_values(s.current.frame.locals, local_types(program[s.active as int]))
}

pub open spec fn args_for(def: CallFunction, stack: Seq<Value>) -> Seq<Value> {
    stack.subrange((stack.len() - def.params.len()) as int, stack.len() as int)
}

pub open spec fn call_prefix(def: CallFunction, stack: Seq<Value>) -> Seq<Value> {
    stack.subrange(0, (stack.len() - def.params.len()) as int)
}

pub open spec fn args_valid(def: CallFunction, stack: Seq<Value>) -> bool {
    def.params.len() <= stack.len() && typed_values(args_for(def, stack), def.params)
}

pub open spec fn make_continuation(s: CallState, callee: CallFunction) -> Continuation {
    Continuation { caller: s.active, resume_pc: s.current.frame.pc + 1,
        locals: s.current.frame.locals, stack_prefix: call_prefix(callee, s.current.frame.stack),
        result_types: callee.results }
}

pub open spec fn enter_call(s: CallState, callee_id: nat, callee: CallFunction, tail: bool) -> CallState {
    CallState { active: callee_id,
        current: new_activation(callee, args_for(callee, s.current.frame.stack), extended_store(s.current)),
        callers: if tail { s.callers } else { s.callers.push(make_continuation(s, callee)) } }
}

pub open spec fn continuation_valid(program: Seq<CallFunction>, c: Continuation, result_types: Seq<ValueType>) -> bool {
    c.caller < program.len() && c.resume_pc < program[c.caller as int].code.len()
        && typed_values(c.locals, local_types(program[c.caller as int])) && c.result_types == result_types
}

pub open spec fn restore_caller(s: CallState, c: Continuation, values: Seq<Value>, store: ExtendedStore) -> CallState {
    CallState { active: c.caller, callers: s.callers.subrange(0, (s.callers.len() - 1) as int),
        current: MemoryFrame { frame: Frame { pc: c.resume_pc, locals: c.locals,
            stack: c.stack_prefix + values, store: store.core }, data: store.data, memory_types: store.memory_types } }
}

pub open spec fn complete_return(program: Seq<CallFunction>, s: CallState, values: Seq<Value>, store: ExtendedStore) -> CallTransition {
    if s.active >= program.len() || !typed_values(values, program[s.active as int].results) {
        CallTransition::Invalid
    } else if s.callers.len() == 0 {
        CallTransition::Returned(values, store)
    } else {
        let c = s.callers.last();
        if continuation_valid(program, c, program[s.active as int].results) {
            CallTransition::Next(restore_caller(s, c, values, store))
        } else { CallTransition::Invalid }
    }
}

pub open spec fn lift_call_inner(program: Seq<CallFunction>, s: CallState, inner: MemoryTransition) -> CallTransition {
    match inner {
        MemoryTransition::Next(next) => CallTransition::Next(CallState { current: next, ..s }),
        MemoryTransition::Return(values, store) => complete_return(program, s, values, store),
        MemoryTransition::Trap(trap, store) => CallTransition::Trap(trap, store),
        MemoryTransition::Invalid => CallTransition::Invalid,
    }
}

#[verifier::opaque]
pub open spec fn call_step(program: Seq<CallFunction>, s: CallState, allocation_succeeds: bool) -> CallTransition {
    if !active_valid(program, s) { CallTransition::Invalid }
    else {
        let def = program[s.active as int];
        match def.code[s.current.frame.pc as int] {
            CallInstr::Core(_) => lift_call_inner(program, s, lift_core_step(project_core(def), s.current)),
            CallInstr::Memory(op) => lift_call_inner(program, s, memory_step(s.current, op, allocation_succeeds)),
            CallInstr::Direct(callee) => if callee >= program.len() || s.current.frame.pc + 1 >= def.code.len() {
                CallTransition::Invalid
            } else if !args_valid(program[callee as int], s.current.frame.stack) {
                CallTransition::Invalid
            } else {
                CallTransition::Next(enter_call(s, callee, program[callee as int], false))
            },
            CallInstr::Tail(callee) => if callee >= program.len() {
                CallTransition::Invalid
            } else if !args_valid(program[callee as int], s.current.frame.stack)
                || program[callee as int].results != def.results {
                CallTransition::Invalid
            } else {
                // In the admitted integer-only type slice, result matching is
                // exact equality. Tail calls replace, not push, activation.
                CallTransition::Next(enter_call(s, callee, program[callee as int], true))
            },
        }
    }
}

// A finite source step bound, not Igata fuel or call-stack resource limits.
// Pure integer call fixtures below do not use growth. For general growth the
// explicit allocation choice in call_step can vary at each individual step.
pub open spec fn eval_call_steps(program: Seq<CallFunction>, s: CallState, bound: nat, allocation_succeeds: bool) -> CallTransition
    decreases bound,
{
    if bound == 0 { CallTransition::Next(s) }
    else { match call_step(program, s, allocation_succeeds) {
        CallTransition::Next(t) => eval_call_steps(program, t, (bound - 1) as nat, allocation_succeeds),
        terminal => terminal,
    } }
}

pub proof fn lemma_initialized_locals(def: CallFunction, args: Seq<Value>)
    requires typed_values(args, def.params),
    ensures typed_values(initialized_locals(def, args), local_types(def)),
        initialized_locals(def, args).len() == def.params.len() + def.extra_locals.len(),
        forall |i: int| 0 <= i < def.params.len() ==> #[trigger] initialized_locals(def, args)[i] == args[i],
        forall |i: int| 0 <= i < def.extra_locals.len()
            ==> #[trigger] initialized_locals(def, args)[def.params.len() + i] == zero_value(def.extra_locals[i]),
{
    let values = initialized_locals(def, args);
    let types = local_types(def);
    assert forall |i: int| 0 <= i < values.len() implies #[trigger] value_type(values[i]) == types[i] by {
        if i < args.len() { assert(values[i] == args[i] && types[i] == def.params[i]); }
        else {
            let j = i - args.len();
            assert(values[i] == zero_value(def.extra_locals[j]) && types[i] == def.extra_locals[j]);
        }
    }
}

pub proof fn lemma_call_arguments_split(def: CallFunction, stack: Seq<Value>)
    requires args_valid(def, stack),
    ensures call_prefix(def, stack) + args_for(def, stack) == stack,
        call_prefix(def, stack).len() == stack.len() - def.params.len(),
        args_for(def, stack).len() == def.params.len(),
        typed_values(args_for(def, stack), def.params),
{
    assert(call_prefix(def, stack) + args_for(def, stack) =~= stack);
}

pub proof fn lemma_direct_call_exact(program: Seq<CallFunction>, s: CallState, callee: nat)
    requires active_valid(program, s), callee < program.len(),
        program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Direct(callee),
        s.current.frame.pc + 1 < program[s.active as int].code.len(),
        args_valid(program[callee as int], s.current.frame.stack),
    ensures call_step(program, s, false) == CallTransition::Next(enter_call(s, callee, program[callee as int], false)),
        call_step(program, s, true) == call_step(program, s, false),
        ({ let next = enter_call(s, callee, program[callee as int], false);
            next.active == callee && next.current.frame.pc == 0 && next.current.frame.stack.len() == 0
            && typed_values(next.current.frame.locals, local_types(program[callee as int]))
            && extended_store(next.current) == extended_store(s.current)
            && next.callers.len() == s.callers.len() + 1
            && next.callers.last().caller == s.active && next.callers.last().resume_pc == s.current.frame.pc + 1
            && next.callers.last().locals == s.current.frame.locals
            && next.callers.last().stack_prefix + args_for(program[callee as int], s.current.frame.stack) == s.current.frame.stack
            && continuation_valid(program, next.callers.last(), program[callee as int].results)
        }),
{
    reveal(call_step);
    let def = program[callee as int];
    lemma_call_arguments_split(def, s.current.frame.stack);
    lemma_initialized_locals(def, args_for(def, s.current.frame.stack));
}

pub proof fn lemma_tail_call_exact(program: Seq<CallFunction>, s: CallState, callee: nat)
    requires active_valid(program, s), callee < program.len(),
        program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Tail(callee),
        args_valid(program[callee as int], s.current.frame.stack),
        program[callee as int].results == program[s.active as int].results,
    ensures call_step(program, s, false) == CallTransition::Next(enter_call(s, callee, program[callee as int], true)),
        call_step(program, s, true) == call_step(program, s, false),
        ({ let next = enter_call(s, callee, program[callee as int], true);
            next.active == callee && next.current.frame.pc == 0 && next.current.frame.stack.len() == 0
            && typed_values(next.current.frame.locals, local_types(program[callee as int]))
            && extended_store(next.current) == extended_store(s.current)
            && next.callers == s.callers
        }),
{
    reveal(call_step);
    let def = program[callee as int];
    lemma_initialized_locals(def, args_for(def, s.current.frame.stack));
}

pub proof fn lemma_wrong_call_args_invalid(program: Seq<CallFunction>, s: CallState, callee: nat)
    requires active_valid(program, s), callee < program.len(),
        (program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Direct(callee)
        || program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Tail(callee)),
        !args_valid(program[callee as int], s.current.frame.stack),
    ensures call_step(program, s, false) == CallTransition::Invalid,
{
    reveal(call_step);
}

pub proof fn lemma_tail_result_mismatch_invalid(program: Seq<CallFunction>, s: CallState, callee: nat)
    requires active_valid(program, s), callee < program.len(),
        program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Tail(callee),
        program[callee as int].results != program[s.active as int].results,
    ensures call_step(program, s, false) == CallTransition::Invalid,
{
    reveal(call_step);
}

pub proof fn lemma_invalid_target(program: Seq<CallFunction>, s: CallState, callee: nat)
    requires active_valid(program, s), callee >= program.len(),
        (program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Direct(callee)
        || program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Tail(callee)),
    ensures call_step(program, s, false) == CallTransition::Invalid,
{
    reveal(call_step);
}

pub proof fn lemma_return_to_caller(program: Seq<CallFunction>, s: CallState, values: Seq<Value>, store: ExtendedStore)
    requires s.active < program.len(), typed_values(values, program[s.active as int].results),
        s.callers.len() > 0, continuation_valid(program, s.callers.last(), program[s.active as int].results),
    ensures complete_return(program, s, values, store) == CallTransition::Next(restore_caller(s, s.callers.last(), values, store)),
        ({ let next = restore_caller(s, s.callers.last(), values, store);
            next.active == s.callers.last().caller && active_valid(program, next)
            && next.current.frame.pc == s.callers.last().resume_pc && next.current.frame.locals == s.callers.last().locals
            && next.current.frame.stack == s.callers.last().stack_prefix + values
            && extended_store(next.current) == store && next.callers.len() + 1 == s.callers.len()
            && next.callers == s.callers.subrange(0, (s.callers.len() - 1) as int)
        }),
{
}

pub proof fn lemma_return_to_top(program: Seq<CallFunction>, s: CallState, values: Seq<Value>, store: ExtendedStore)
    requires s.active < program.len(), typed_values(values, program[s.active as int].results), s.callers.len() == 0,
    ensures complete_return(program, s, values, store) == CallTransition::Returned(values, store),
{
}

pub proof fn lemma_wrong_return_types_invalid(program: Seq<CallFunction>, s: CallState, values: Seq<Value>, store: ExtendedStore)
    requires s.active < program.len(), !typed_values(values, program[s.active as int].results),
    ensures complete_return(program, s, values, store) == CallTransition::Invalid,
{
}

pub proof fn lemma_projected_core_step(program: Seq<CallFunction>, s: CallState, op: Instr)
    requires active_valid(program, s), program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Core(op),
    ensures project_core(program[s.active as int]).code[s.current.frame.pc as int] == op,
        project_core(program[s.active as int]).code.len() == program[s.active as int].code.len(),
        call_step(program, s, false) == lift_call_inner(program, s, lift_core_step(project_core(program[s.active as int]), s.current)),
{
    reveal(call_step);
}

pub proof fn lemma_projected_memory_step(program: Seq<CallFunction>, s: CallState, op: MemoryOp, allocation_succeeds: bool)
    requires active_valid(program, s), program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Memory(op),
    ensures call_step(program, s, allocation_succeeds) == lift_call_inner(program, s, memory_step(s.current, op, allocation_succeeds)),
{
    reveal(call_step);
}

pub proof fn lemma_core_trap_propagation(program: Seq<CallFunction>, s: CallState, op: Instr, trap: TrapKind, store: ExtendedStore)
    requires active_valid(program, s), program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Core(op),
        lift_core_step(project_core(program[s.active as int]), s.current) == MemoryTransition::Trap(trap, store),
    ensures call_step(program, s, false) == CallTransition::Trap(trap, store),
{
    lemma_projected_core_step(program, s, op);
}

pub proof fn lemma_memory_trap_propagation(program: Seq<CallFunction>, s: CallState, op: MemoryOp, trap: TrapKind, store: ExtendedStore, allocation_succeeds: bool)
    requires active_valid(program, s), program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Memory(op),
        memory_step(s.current, op, allocation_succeeds) == MemoryTransition::Trap(trap, store),
    ensures call_step(program, s, allocation_succeeds) == CallTransition::Trap(trap, store),
{
    lemma_projected_memory_step(program, s, op, allocation_succeeds);
}

pub proof fn lemma_call_eval_concat(program: Seq<CallFunction>, s: CallState, mid: CallState, a: nat, b: nat, allocation_succeeds: bool)
    requires eval_call_steps(program, s, a, allocation_succeeds) == CallTransition::Next(mid),
    ensures eval_call_steps(program, s, a + b, allocation_succeeds) == eval_call_steps(program, mid, b, allocation_succeeds),
    decreases a,
{
    if a > 0 {
        match call_step(program, s, allocation_succeeds) {
            CallTransition::Next(t) => {
                lemma_call_eval_concat(program, t, mid, (a - 1) as nat, b, allocation_succeeds);
            },
            _ => {},
        }
    }
}


// The direct-call and return layout compose for arbitrary typed results and
// an arbitrary resulting store. The callee's actual instruction semantics
// are a separate obligation; the fixture below supplies an exact raw body.
pub proof fn lemma_call_return_layout(program: Seq<CallFunction>, s: CallState, callee: nat, values: Seq<Value>, store: ExtendedStore)
    requires active_valid(program, s), callee < program.len(),
        program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Direct(callee),
        s.current.frame.pc + 1 < program[s.active as int].code.len(),
        args_valid(program[callee as int], s.current.frame.stack),
        typed_values(values, program[callee as int].results),
    ensures complete_return(program, enter_call(s, callee, program[callee as int], false), values, store)
        == CallTransition::Next(CallState { active: s.active, callers: s.callers,
            current: MemoryFrame { frame: Frame { pc: s.current.frame.pc + 1, locals: s.current.frame.locals,
                stack: call_prefix(program[callee as int], s.current.frame.stack) + values, store: store.core },
                data: store.data, memory_types: store.memory_types } }),
{
    lemma_direct_call_exact(program, s, callee);
    let entered = enter_call(s, callee, program[callee as int], false);
    lemma_return_to_caller(program, entered, values, store);
    assert(entered.callers.subrange(0, s.callers.len() as int) =~= s.callers);
}

pub proof fn lemma_tail_return_layout(program: Seq<CallFunction>, s: CallState, callee: nat, values: Seq<Value>, store: ExtendedStore)
    requires active_valid(program, s), callee < program.len(),
        program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Tail(callee),
        args_valid(program[callee as int], s.current.frame.stack),
        program[callee as int].results == program[s.active as int].results,
        typed_values(values, program[callee as int].results),
    ensures complete_return(program, enter_call(s, callee, program[callee as int], true), values, store)
        == complete_return(program, s, values, store),
{
    lemma_tail_call_exact(program, s, callee);
}

// Conditional source layout equivalence: if the direct-call layout were
// resumed at an immediate explicit return, its results and resulting store
// are the same as a tail activation returning directly. The premise is an
// already validated call/return pair and an identical callee outcome, not a
// claim that the executable optimizer recognized/implemented that rewrite.
pub proof fn lemma_tail_elides_direct_then_return(program: Seq<CallFunction>, s: CallState, callee: nat, values: Seq<Value>, store: ExtendedStore)
    requires active_valid(program, s), callee < program.len(),
        program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Tail(callee),
        s.current.frame.pc + 1 < program[s.active as int].code.len(),
        program[s.active as int].code[(s.current.frame.pc + 1) as int] == CallInstr::Core(Instr::ExtraControl(ExtraControlOp::Return)),
        args_valid(program[callee as int], s.current.frame.stack),
        program[callee as int].results == program[s.active as int].results,
        typed_values(values, program[callee as int].results),
    ensures match complete_return(program, enter_call(s, callee, program[callee as int], false), values, store) {
        CallTransition::Next(resumed) => call_step(program, resumed, false)
            == complete_return(program, enter_call(s, callee, program[callee as int], true), values, store),
        _ => false,
    },
{
    let callee_def = program[callee as int];
    let direct = enter_call(s, callee, callee_def, false);
    let cont = make_continuation(s, callee_def);
    assert(direct.callers.last() == cont);
    assert(continuation_valid(program, cont, callee_def.results));
    lemma_return_to_caller(program, direct, values, store);
    let resumed = restore_caller(direct, cont, values, store);
    assert(resumed.callers =~= s.callers);
    let suffix = resumed.current.frame.stack.subrange(
        (resumed.current.frame.stack.len() - values.len()) as int, resumed.current.frame.stack.len() as int);
    assert(suffix =~= values);
    lemma_projected_core_step(program, resumed, Instr::ExtraControl(ExtraControlOp::Return));
    lemma_explicit_return_transition(project_core(program[resumed.active as int]), resumed.current.frame);
    assert(lift_core_step(project_core(program[resumed.active as int]), resumed.current) == MemoryTransition::Return(values, store));
    lemma_tail_return_layout(program, s, callee, values, store);
}

pub proof fn lemma_call_local_get(program: Seq<CallFunction>, s: CallState, index: nat)
    requires active_valid(program, s), index < s.current.frame.locals.len(),
        program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Core(Instr::LocalGet(index)),
    ensures call_step(program, s, false) == CallTransition::Next(CallState { current: MemoryFrame {
        frame: Frame { pc: s.current.frame.pc + 1,
            stack: s.current.frame.stack.push(s.current.frame.locals[index as int]), ..s.current.frame },
        ..s.current }, ..s }),
{
    lemma_projected_core_step(program, s, Instr::LocalGet(index));
}

pub proof fn lemma_call_global_set(program: Seq<CallFunction>, s: CallState, index: nat, value: Value)
    requires active_valid(program, s), s.current.frame.stack.len() > 0, s.current.frame.stack.last() == value,
        index < s.current.frame.store.globals.len(), s.current.frame.store.globals[index as int].mutable,
        value_type(value) == value_type(s.current.frame.store.globals[index as int].value),
        program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Core(Instr::GlobalSet(index)),
    ensures call_step(program, s, false) == CallTransition::Next(CallState { current: MemoryFrame {
        frame: Frame { pc: s.current.frame.pc + 1,
            stack: s.current.frame.stack.subrange(0, (s.current.frame.stack.len() - 1) as int),
            store: Store { globals: s.current.frame.store.globals.update(index as int,
                Global { value, ..s.current.frame.store.globals[index as int] }), ..s.current.frame.store }, ..s.current.frame },
        ..s.current }, ..s }),
{
    lemma_projected_core_step(program, s, Instr::GlobalSet(index));
    lemma_global_set_typed(s.current.frame, index, value);
}

pub proof fn lemma_call_end(program: Seq<CallFunction>, s: CallState)
    requires active_valid(program, s), typed_values(s.current.frame.stack, program[s.active as int].results),
        program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Core(Instr::End),
    ensures call_step(program, s, false) == complete_return(program, s, s.current.frame.stack, extended_store(s.current)),
{
    lemma_projected_core_step(program, s, Instr::End);
}

pub proof fn lemma_call_unreachable(program: Seq<CallFunction>, s: CallState)
    requires active_valid(program, s),
        program[s.active as int].code[s.current.frame.pc as int] == CallInstr::Core(Instr::ExtraControl(ExtraControlOp::Unreachable)),
    ensures call_step(program, s, false) == CallTransition::Trap(TrapKind::Unreachable, extended_store(s.current)),
{
    lemma_projected_core_step(program, s, Instr::ExtraControl(ExtraControlOp::Unreachable));
    lemma_unreachable_transition(project_core(program[s.active as int]), s.current.frame);
}

// Exact raw fixture: caller keeps an i64 prefix below an i32 argument,
// callee writes the argument to a mutable i32 global, and either returns
// normally or executes unreachable afterwards. Both observable outcomes keep
// the callee's completed write, not a stale caller store snapshot.
pub open spec fn setter_program(trap_after: bool) -> Seq<CallFunction> {
    seq![CallFunction { params: seq![ValueType::I64, ValueType::I32], extra_locals: Seq::empty(),
        results: seq![ValueType::I64], code: seq![CallInstr::Core(Instr::LocalGet(0)),
            CallInstr::Core(Instr::LocalGet(1)), CallInstr::Direct(1), CallInstr::Core(Instr::End)] },
        CallFunction { params: seq![ValueType::I32], extra_locals: seq![ValueType::I64], results: Seq::empty(),
            code: if trap_after { seq![CallInstr::Core(Instr::LocalGet(0)), CallInstr::Core(Instr::GlobalSet(0)),
                CallInstr::Core(Instr::ExtraControl(ExtraControlOp::Unreachable)), CallInstr::Core(Instr::End)] }
            else { seq![CallInstr::Core(Instr::LocalGet(0)), CallInstr::Core(Instr::GlobalSet(0)), CallInstr::Core(Instr::End)] } }]
}

pub open spec fn setter_start(store: ExtendedStore, retained: u64, value: u32, trap_after: bool) -> CallState {
    CallState { active: 0, callers: Seq::empty(), current: new_activation(setter_program(trap_after)[0],
        seq![Value::I64(retained), Value::I32(value)], store) }
}

pub open spec fn setter_before_call(store: ExtendedStore, retained: u64, value: u32, trap_after: bool) -> CallState {
    let s = setter_start(store, retained, value, trap_after);
    CallState { current: MemoryFrame { frame: Frame { pc: 2, stack: seq![Value::I64(retained), Value::I32(value)],
        ..s.current.frame }, ..s.current }, ..s }
}

pub open spec fn setter_entered(store: ExtendedStore, retained: u64, value: u32, trap_after: bool) -> CallState {
    enter_call(setter_before_call(store, retained, value, trap_after), 1, setter_program(trap_after)[1], false)
}

pub open spec fn setter_updated_store(store: ExtendedStore, value: u32) -> ExtendedStore {
    ExtendedStore { core: Store { globals: store.core.globals.update(0, Global { value: Value::I32(value),
        ..store.core.globals[0] }), ..store.core }, ..store }
}

pub open spec fn setter_after_write(store: ExtendedStore, retained: u64, value: u32, trap_after: bool) -> CallState {
    let s = setter_entered(store, retained, value, trap_after);
    CallState { current: MemoryFrame { frame: Frame { pc: 2, stack: Seq::empty(),
        store: setter_updated_store(store, value).core, ..s.current.frame }, ..s.current }, ..s }
}

pub proof fn lemma_setter_enter(store: ExtendedStore, retained: u64, value: u32, trap_after: bool)
    ensures eval_call_steps(setter_program(trap_after), setter_start(store, retained, value, trap_after), 3, false)
        == CallTransition::Next(setter_entered(store, retained, value, trap_after)),
{
    let p = setter_program(trap_after);
    let s = setter_start(store, retained, value, trap_after);
    let one = CallState { current: MemoryFrame { frame: Frame { pc: 1, stack: seq![Value::I64(retained)],
        ..s.current.frame }, ..s.current }, ..s };
    let two = setter_before_call(store, retained, value, trap_after);
    assert(s.current.frame.locals =~= seq![Value::I64(retained), Value::I32(value)]);
    assert(active_valid(p, s));
    lemma_call_local_get(p, s, 0);
    assert(call_step(p, s, false) == CallTransition::Next(one));
    assert(active_valid(p, one));
    lemma_call_local_get(p, one, 1);
    assert(one.current.frame.stack.push(Value::I32(value)) =~= two.current.frame.stack);
    assert(call_step(p, one, false) == CallTransition::Next(two));
    assert(active_valid(p, two));
    assert(args_valid(p[1], two.current.frame.stack));
    lemma_direct_call_exact(p, two, 1);
    reveal_with_fuel(eval_call_steps, 4);
}

pub proof fn lemma_setter_write(store: ExtendedStore, retained: u64, value: u32, trap_after: bool)
    requires store.core.globals.len() > 0, store.core.globals[0].mutable,
        value_type(store.core.globals[0].value) == ValueType::I32,
    ensures eval_call_steps(setter_program(trap_after), setter_entered(store, retained, value, trap_after), 2, false)
        == CallTransition::Next(setter_after_write(store, retained, value, trap_after)),
{
    let p = setter_program(trap_after);
    let s = setter_entered(store, retained, value, trap_after);
    let one = CallState { current: MemoryFrame { frame: Frame { pc: 1, stack: seq![Value::I32(value)],
        ..s.current.frame }, ..s.current }, ..s };
    assert(s.current.frame.locals =~= seq![Value::I32(value), Value::I64(0)]);
    assert(active_valid(p, s));
    lemma_call_local_get(p, s, 0);
    assert(call_step(p, s, false) == CallTransition::Next(one));
    assert(active_valid(p, one));
    lemma_call_global_set(p, one, 0, Value::I32(value));
    let written = setter_after_write(store, retained, value, trap_after);
    assert(one.current.frame.stack.subrange(0, 0) =~= written.current.frame.stack);
    assert(call_step(p, one, false) == CallTransition::Next(written));
    reveal_with_fuel(eval_call_steps, 3);
}

pub proof fn lemma_setter_finish(store: ExtendedStore, retained: u64, value: u32)
    requires store.core.globals.len() > 0, store.core.globals[0].mutable,
        value_type(store.core.globals[0].value) == ValueType::I32,
    ensures
        eval_call_steps(setter_program(false), setter_after_write(store, retained, value, false), 2, false)
            == CallTransition::Returned(seq![Value::I64(retained)], setter_updated_store(store, value)),
        eval_call_steps(setter_program(true), setter_after_write(store, retained, value, true), 1, false)
            == CallTransition::Trap(TrapKind::Unreachable, setter_updated_store(store, value)),
{
    let p = setter_program(false);
    let s = setter_after_write(store, retained, value, false);
    let updated = setter_updated_store(store, value);
    assert(s.current.frame.locals =~= seq![Value::I32(value), Value::I64(0)]);
    assert(active_valid(p, s));
    lemma_call_end(p, s);
    assert(s.callers.len() == 1);
    assert(s.callers.last().stack_prefix =~= seq![Value::I64(retained)]);
    assert(continuation_valid(p, s.callers.last(), Seq::empty()));
    lemma_return_to_caller(p, s, Seq::empty(), updated);
    let ret = restore_caller(s, s.callers.last(), Seq::empty(), updated);
    assert(call_step(p, s, false) == CallTransition::Next(ret));
    assert(ret.current.frame.stack =~= seq![Value::I64(retained)]);
    lemma_call_end(p, ret);
    lemma_return_to_top(p, ret, ret.current.frame.stack, updated);
    assert(call_step(p, ret, false) == CallTransition::Returned(seq![Value::I64(retained)], updated));
    let trap_p = setter_program(true);
    let trap_s = setter_after_write(store, retained, value, true);
    assert(trap_s.current.frame.locals =~= seq![Value::I32(value), Value::I64(0)]);
    assert(active_valid(trap_p, trap_s));
    lemma_call_unreachable(trap_p, trap_s);
    reveal_with_fuel(eval_call_steps, 3);
}

pub proof fn lemma_setter_full_trace(store: ExtendedStore, retained: u64, value: u32, trap_after: bool)
    requires store.core.globals.len() > 0, store.core.globals[0].mutable,
        value_type(store.core.globals[0].value) == ValueType::I32,
    ensures if trap_after {
        eval_call_steps(setter_program(true), setter_start(store, retained, value, true), 6, false)
            == CallTransition::Trap(TrapKind::Unreachable, setter_updated_store(store, value))
    } else {
        eval_call_steps(setter_program(false), setter_start(store, retained, value, false), 7, false)
            == CallTransition::Returned(seq![Value::I64(retained)], setter_updated_store(store, value))
    },
{
    let p = setter_program(trap_after);
    let start = setter_start(store, retained, value, trap_after);
    let entered = setter_entered(store, retained, value, trap_after);
    let written = setter_after_write(store, retained, value, trap_after);
    lemma_setter_enter(store, retained, value, trap_after);
    lemma_setter_write(store, retained, value, trap_after);
    lemma_setter_finish(store, retained, value);
    let finish_steps = if trap_after { 1nat } else { 2nat };
    lemma_call_eval_concat(p, entered, written, 2, finish_steps, false);
    lemma_call_eval_concat(p, start, entered, 3, 2 + finish_steps, false);
}

}
