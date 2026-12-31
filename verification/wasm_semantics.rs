//! Proof-only model of selected WebAssembly instruction semantics.
//! Not linked into the translator or emitted Rust. See wasm_semantics.md.
use vstd::prelude::*;

verus! {

pub ghost enum ValueType { I32, I64 }

pub ghost enum Value {
    I32(u32),
    I64(u64),
}

pub ghost struct Global {
    pub value: Value,
    pub mutable: bool,
}

pub ghost struct Store {
    pub memories: Seq<Seq<u8>>,
    pub globals: Seq<Global>,
}

pub ghost struct Frame {
    pub pc: nat,
    pub locals: Seq<Value>,
    pub stack: Seq<Value>,
    pub store: Store,
}

// A validated structured branch gives a CFG target, the stack height
// below that control frame, and the label's result/parameter types.
// Proving this CFG extraction from arbitrary WAT is a separate obligation.
pub ghost struct Label {
    pub target: nat,
    pub base: nat,
    pub types: Seq<ValueType>,
}

pub ghost enum Instr {
    LocalGet(nat),
    I32Const(u32),
    I32Add,
    I32And,
    I32Mul,
    I32Rotl,
    I32DivU,
    Br(Label),
    BrIf(Label),
    End,
}

pub ghost struct Function {
    pub code: Seq<Instr>,
    pub local_types: Seq<ValueType>,
    pub results: Seq<ValueType>,
}

pub ghost enum TrapKind {
    IntegerDivisionByZero,
    FuelExhausted,
    DeadlineExceeded,
    Cancelled,
}

// Invalid denotes ill-typed/out-of-scope source program or frame, not a
// WebAssembly runtime trap. Next at a proof evaluation bound is not a trap.
pub ghost enum Transition {
    Next(Frame),
    Return(Seq<Value>, Store),
    Trap(TrapKind, Store),
    Invalid,
}

pub open spec fn value_type(value: Value) -> ValueType {
    match value {
        Value::I32(_) => ValueType::I32,
        Value::I64(_) => ValueType::I64,
    }
}

pub open spec fn typed_values(values: Seq<Value>, types: Seq<ValueType>) -> bool {
    values.len() == types.len()
    && forall |i: int| 0 <= i < values.len() ==> #[trigger] value_type(values[i]) == types[i]
}

// WebAssembly bit patterns, independent of Igata's registers and folds.
// Math modulo is over mathematical integers, not native overflow.
pub open spec fn i32_add(left: u32, right: u32) -> u32 {
    (((left as int) + (right as int)) % 4294967296) as u32
}
pub open spec fn i32_mul(left: u32, right: u32) -> u32 {
    (((left as int) * (right as int)) % 4294967296) as u32
}
pub open spec fn i32_and(left: u32, right: u32) -> u32 {
    left & right
}
pub open spec fn i32_rotl(left: u32, right: u32) -> u32 {
    let shift = right & 31u32;
    if shift == 0u32 {
        left
    } else {
        (left << shift) | (left >> ((32 - shift as int) as u32))
    }
}
pub open spec fn raw_slot_i32(raw: u64) -> u32 {
    ((raw as int) % 4294967296) as u32
}

pub open spec fn advance(frame: Frame, stack: Seq<Value>) -> Transition {
    Transition::Next(Frame { pc: frame.pc + 1, stack, ..frame })
}

pub open spec fn branch(frame: Frame, label: Label, code_len: nat) -> Transition {
    let len = frame.stack.len();
    let keep = label.types.len();
    if label.target >= code_len || label.base + keep > len {
        Transition::Invalid
    } else {
        let args = frame.stack.subrange((len - keep) as int, len as int);
        if !typed_values(args, label.types) {
            Transition::Invalid
        } else {
            Transition::Next(Frame {
                pc: label.target,
                stack: frame.stack.subrange(0, label.base as int) + args,
                ..frame
            })
        }
    }
}

// Raw source instructions operate on a typed operand stack. Values popped
// for the right operand are above the left operand. No optimizer identity
// or generated scratch-register convention appears in this interpreter.
pub open spec fn binary(frame: Frame, op: Instr) -> Transition {
    let len = frame.stack.len();
    if len < 2 {
        Transition::Invalid
    } else {
        match (frame.stack[(len - 2) as int], frame.stack[(len - 1) as int]) {
            (Value::I32(left), Value::I32(right)) => {
                let prefix = frame.stack.subrange(0, (len - 2) as int);
                match op {
                    Instr::I32Add => advance(frame, prefix.push(Value::I32(i32_add(left, right)))),
                    Instr::I32And => advance(frame, prefix.push(Value::I32(i32_and(left, right)))),
                    Instr::I32Mul => advance(frame, prefix.push(Value::I32(i32_mul(left, right)))),
                    Instr::I32Rotl => advance(frame, prefix.push(Value::I32(i32_rotl(left, right)))),
                    Instr::I32DivU => if right == 0u32 {
                        Transition::Trap(TrapKind::IntegerDivisionByZero, frame.store)
                    } else {
                        advance(frame, prefix.push(Value::I32(((left as int) / (right as int)) as u32)))
                    },
                    _ => Transition::Invalid,
                }
            },
            _ => Transition::Invalid,
        }
    }
}

pub open spec fn wasm_step(function: Function, frame: Frame) -> Transition {
    if frame.pc >= function.code.len() {
        Transition::Invalid
    } else {
        match function.code[frame.pc as int] {
            Instr::LocalGet(index) => if index < frame.locals.len()
                && index < function.local_types.len()
                && value_type(frame.locals[index as int]) == function.local_types[index as int]
            {
                advance(frame, frame.stack.push(frame.locals[index as int]))
            } else {
                Transition::Invalid
            },
            Instr::I32Const(value) => advance(frame, frame.stack.push(Value::I32(value))),
            Instr::I32Add | Instr::I32And | Instr::I32Mul | Instr::I32Rotl | Instr::I32DivU =>
                binary(frame, function.code[frame.pc as int]),
            Instr::Br(label) => branch(frame, label, function.code.len()),
            Instr::BrIf(label) => if frame.stack.len() == 0 {
                Transition::Invalid
            } else {
                let top = (frame.stack.len() - 1) as int;
                match frame.stack[top] {
                    Value::I32(condition) => {
                        let next = Frame { stack: frame.stack.subrange(0, top), ..frame };
                        if condition != 0u32 {
                            branch(next, label, function.code.len())
                        } else {
                            advance(next, next.stack)
                        }
                    },
                    _ => Transition::Invalid,
                }
            },
            Instr::End => if typed_values(frame.stack, function.results) {
                Transition::Return(frame.stack, frame.store)
            } else {
                Transition::Invalid
            },
        }
    }
}

// steps_left is a proof-unrolling bound. It is not guest fuel and it
// cannot create a Wasm or Igata runtime trap.
pub open spec fn eval_steps(function: Function, frame: Frame, steps_left: nat) -> Transition
    decreases steps_left
{
    if steps_left == 0 {
        Transition::Next(frame)
    } else {
        match wasm_step(function, frame) {
            Transition::Next(next) => eval_steps(function, next, (steps_left - 1) as nat),
            terminal => terminal,
        }
    }
}

// The exact unoptimized instructions in tests/optimizer.rs export "chain".
// Function End is structural and is represented separately from the body.
pub open spec fn chain_function() -> Function {
    Function {
        local_types: seq![ValueType::I32],
        results: seq![ValueType::I32],
        code: seq![
            Instr::LocalGet(0),
            Instr::I32Const(0u32),
            Instr::I32Add,
            Instr::I32Const(0xffff_ffffu32),
            Instr::I32And,
            Instr::I32Const(1u32),
            Instr::I32Mul,
            Instr::I32Const(64u32),
            Instr::I32Rotl,
            Instr::End,
        ],
    }
}

pub open spec fn initial_chain_frame(input: u32, store: Store) -> Frame {
    Frame { pc: 0, locals: seq![Value::I32(input)], stack: Seq::empty(), store }
}

pub open spec fn chain_transition(input: u32, store: Store) -> Transition {
    eval_steps(chain_function(), initial_chain_frame(input, store), 10)
}

pub open spec fn wasm_chain(input: u32) -> Option<u32> {
    let empty_store = Store { memories: Seq::empty(), globals: Seq::empty() };
    match chain_transition(input, empty_store) {
        Transition::Return(values, _) => if values.len() == 1 {
            match values[0] {
                Value::I32(value) => Some(value),
                _ => None,
            }
        } else {
            None
        },
        _ => None,
    }
}

// Igata's separately specified resource-observation contract. Wasm core
// semantics has no "fuel", cancellation flag, or wall-clock deadline.
// Booleans here represent observations at one explicit checkpoint.
pub ghost enum MeterResult {
    Ok(nat),
    Trap(TrapKind, nat),
}

pub open spec fn checkpoint(fuel: nat, cost: nat, cancelled: bool, deadline_expired: bool) -> MeterResult {
    if cancelled {
        MeterResult::Trap(TrapKind::Cancelled, fuel)
    } else if deadline_expired {
        MeterResult::Trap(TrapKind::DeadlineExceeded, fuel)
    } else if fuel < cost {
        MeterResult::Trap(TrapKind::FuelExhausted, fuel)
    } else {
        MeterResult::Ok((fuel - cost) as nat)
    }
}

pub ghost enum MeteredTransition {
    Return(Seq<Value>, Store, nat),
    Trap(TrapKind, Store, nat),
    Invalid,
}

pub open spec fn meter_chain(
    input: u32,
    store: Store,
    fuel: nat,
    cancel_before: bool,
    deadline_before: bool,
    cancel_end: bool,
    deadline_end: bool,
) -> MeteredTransition {
    match checkpoint(fuel, 9, cancel_before, deadline_before) {
        MeterResult::Trap(kind, remaining) => MeteredTransition::Trap(kind, store, remaining),
        MeterResult::Ok(remaining) => match chain_transition(input, store) {
            Transition::Return(values, final_store) =>
                match checkpoint(remaining, 1, cancel_end, deadline_end) {
                    MeterResult::Ok(final_fuel) =>
                        MeteredTransition::Return(values, final_store, final_fuel),
                    MeterResult::Trap(kind, final_fuel) =>
                        MeteredTransition::Trap(kind, final_store, final_fuel),
                },
            Transition::Trap(kind, final_store) => MeteredTransition::Trap(kind, final_store, remaining),
            _ => MeteredTransition::Invalid,
        },
    }
}

// Initial compiler-transformation obligations. These are the identities
// applied to the raw typed operation sequence, not a second executable
// implementation of the emitted Rust function.
pub proof fn lemma_i32_chain_identities(input: u32)
    ensures
        i32_add(input, 0u32) == input,
        i32_and(input, 0xffff_ffffu32) == input,
        i32_mul(input, 1u32) == input,
        i32_rotl(input, 64u32) == input,
{
    assert((input as int) % 4294967296 == input as int) by (nonlinear_arith);
    assert((input as int) * 1 == input as int);
    assert(input & 0xffff_ffffu32 == input) by (bit_vector);
    assert(64u32 & 31u32 == 0u32) by (bit_vector);
}

pub proof fn lemma_chain_store(input: u32, store: Store)
    ensures chain_transition(input, store) == Transition::Return(seq![Value::I32(input)], store),
{
    lemma_i32_chain_identities(input);
    let f = chain_function();
    let v = Value::I32(input);
    let one = seq![v];
    let s0 = initial_chain_frame(input, store);
    let s1 = Frame { pc: 1, stack: one, ..s0 };
    let s2 = Frame { pc: 2, stack: seq![v, Value::I32(0u32)], ..s1 };
    let s3 = Frame { pc: 3, stack: one, ..s2 };
    let s4 = Frame { pc: 4, stack: seq![v, Value::I32(0xffff_ffffu32)], ..s3 };
    let s5 = Frame { pc: 5, stack: one, ..s4 };
    let s6 = Frame { pc: 6, stack: seq![v, Value::I32(1u32)], ..s5 };
    let s7 = Frame { pc: 7, stack: one, ..s6 };
    let s8 = Frame { pc: 8, stack: seq![v, Value::I32(64u32)], ..s7 };
    let s9 = Frame { pc: 9, stack: one, ..s8 };

    assert(f.code.len() == 10);
    assert(s0.locals[0] == v);
    assert(f.local_types[0] == ValueType::I32);
    assert(wasm_step(f, s0) == Transition::Next(s1));
    assert(f.code[1] == Instr::I32Const(0u32));
    assert(s1.stack.push(Value::I32(0u32)) =~= s2.stack);
    assert(wasm_step(f, s1) == Transition::Next(s2));
    assert(s2.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    assert(wasm_step(f, s2) == Transition::Next(s3));
    assert(f.code[3] == Instr::I32Const(0xffff_ffffu32));
    assert(s3.stack.push(Value::I32(0xffff_ffffu32)) =~= s4.stack);
    assert(wasm_step(f, s3) == Transition::Next(s4));
    assert(s4.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    assert(wasm_step(f, s4) == Transition::Next(s5));
    assert(f.code[5] == Instr::I32Const(1u32));
    assert(s5.stack.push(Value::I32(1u32)) =~= s6.stack);
    assert(wasm_step(f, s5) == Transition::Next(s6));
    assert(s6.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    assert(wasm_step(f, s6) == Transition::Next(s7));
    assert(f.code[7] == Instr::I32Const(64u32));
    assert(s7.stack.push(Value::I32(64u32)) =~= s8.stack);
    assert(wasm_step(f, s7) == Transition::Next(s8));
    assert(s8.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    assert(wasm_step(f, s8) == Transition::Next(s9));
    assert(typed_values(s9.stack, f.results));
    assert(wasm_step(f, s9) == Transition::Return(one, store));

    assert(eval_steps(f, s9, 1) == Transition::Return(one, store));
    assert(eval_steps(f, s8, 2) == eval_steps(f, s9, 1));
    assert(eval_steps(f, s7, 3) == eval_steps(f, s8, 2));
    assert(eval_steps(f, s6, 4) == eval_steps(f, s7, 3));
    assert(eval_steps(f, s5, 5) == eval_steps(f, s6, 4));
    assert(eval_steps(f, s4, 6) == eval_steps(f, s5, 5));
    assert(eval_steps(f, s3, 7) == eval_steps(f, s4, 6));
    assert(eval_steps(f, s2, 8) == eval_steps(f, s3, 7));
    assert(eval_steps(f, s1, 9) == eval_steps(f, s2, 8));
    assert(eval_steps(f, s0, 10) == eval_steps(f, s1, 9));
    assert(chain_transition(input, store) == Transition::Return(one, store));
}

pub proof fn lemma_chain_identity(input: u32)
    ensures wasm_chain(input) == Some(input),
{
    lemma_chain_store(input, Store { memories: Seq::empty(), globals: Seq::empty() });
}

pub proof fn lemma_chain_no_interruptions(input: u32, store: Store, fuel: nat)
    ensures
        fuel < 9 ==> meter_chain(input, store, fuel, false, false, false, false)
            == MeteredTransition::Trap(TrapKind::FuelExhausted, store, fuel),
        fuel == 9 ==> meter_chain(input, store, fuel, false, false, false, false)
            == MeteredTransition::Trap(TrapKind::FuelExhausted, store, 0),
        fuel >= 10 ==> meter_chain(input, store, fuel, false, false, false, false)
            == MeteredTransition::Return(seq![Value::I32(input)], store, (fuel - 10) as nat),
{
    lemma_chain_store(input, store);
}

// The register ABI can carry a wider raw word. Decoding the source value
// must depend on its low 32 bits rather than on arbitrary upper bits.
pub proof fn lemma_raw_slot_i32(raw: u64)
    ensures raw_slot_i32(raw) == raw as u32,
{
    assert((raw % 4294967296u64) as u32 == raw as u32) by (bit_vector);
    assert((raw as int) % 4294967296 == (raw % 4294967296u64) as int);
}

pub proof fn lemma_checkpoint_priority(fuel: nat, cost: nat)
    ensures
        checkpoint(fuel, cost, true, true)
            == MeterResult::Trap(TrapKind::Cancelled, fuel),
        checkpoint(fuel, cost, true, false)
            == MeterResult::Trap(TrapKind::Cancelled, fuel),
        checkpoint(fuel, cost, false, true)
            == MeterResult::Trap(TrapKind::DeadlineExceeded, fuel),
        fuel < cost ==> checkpoint(fuel, cost, false, false)
            == MeterResult::Trap(TrapKind::FuelExhausted, fuel),
        fuel >= cost ==> checkpoint(fuel, cost, false, false)
            == MeterResult::Ok((fuel - cost) as nat),
{
}

pub proof fn lemma_chain_end_interruption(input: u32, store: Store, fuel: nat)
    requires fuel >= 9,
    ensures
        meter_chain(input, store, fuel, false, false, true, true)
            == MeteredTransition::Trap(TrapKind::Cancelled, store, (fuel - 9) as nat),
        meter_chain(input, store, fuel, false, false, true, false)
            == MeteredTransition::Trap(TrapKind::Cancelled, store, (fuel - 9) as nat),
        meter_chain(input, store, fuel, false, false, false, true)
            == MeteredTransition::Trap(TrapKind::DeadlineExceeded, store, (fuel - 9) as nat),
{
    lemma_chain_store(input, store);
}

// A source CFG branch retains the prefix below a validated label and
// the label's top typed arguments, without changing locals or the store.
pub proof fn lemma_branch_transfer(frame: Frame, label: Label, code_len: nat)
    requires
        label.target < code_len,
        label.base + label.types.len() <= frame.stack.len(),
        typed_values(frame.stack.subrange(
            (frame.stack.len() - label.types.len()) as int,
            frame.stack.len() as int,
        ), label.types),
    ensures branch(frame, label, code_len) == Transition::Next(Frame {
        pc: label.target,
        stack: frame.stack.subrange(0, label.base as int)
            + frame.stack.subrange((frame.stack.len() - label.types.len()) as int, frame.stack.len() as int),
        ..frame
    }),
{
}

pub proof fn lemma_unsigned_div_zero(frame: Frame, input: u32)
    requires frame.stack.len() >= 2,
        frame.stack[(frame.stack.len() - 2) as int] == Value::I32(input),
        frame.stack[(frame.stack.len() - 1) as int] == Value::I32(0u32),
    ensures binary(frame, Instr::I32DivU) == Transition::Trap(TrapKind::IntegerDivisionByZero, frame.store),
{
}

}
