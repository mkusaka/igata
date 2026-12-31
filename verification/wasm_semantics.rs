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

// The memory identity is a resolved store address; module-local indices
// and aliases must first resolve to that identity in the linking proof.
// The declared address type and unsigned memarg are not host pointers.
pub ghost struct MemArg {
    pub memory: nat,
    pub offset: nat,
    pub address_type: ValueType,
}

pub ghost enum Instr {
    ExtraControl(ExtraControlOp),
    BulkMemory(BulkMemoryOp),
    LocalGet(nat),
    LocalSet(nat),
    I32Const(u32),
    I32Eqz,
    I32Add,
    I32Sub,
    I32And,
    I32Mul,
    I32Rotl,
    I32DivU,
    I32DivS,
    I32RemU,
    I32RemS,
    I32Or,
    I32Xor,
    I32Shl,
    I32ShrU,
    I32ShrS,
    I32Rotr,
    I64Add,
    I64Sub,
    I64And,
    I64Mul,
    I64Rotl,
    I64DivU,
    I64DivS,
    I64RemU,
    I64RemS,
    I64Or,
    I64Xor,
    I64Shl,
    I64ShrU,
    I64ShrS,
    I64Rotr,
    I32Eq,
    I32Ne,
    I32LtS,
    I32LtU,
    I32GtS,
    I32GtU,
    I32LeS,
    I32LeU,
    I32GeS,
    I32GeU,
    I64Eq,
    I64Ne,
    I64LtS,
    I64LtU,
    I64GtS,
    I64GtU,
    I64LeS,
    I64LeU,
    I64GeS,
    I64GeU,
    I64Eqz,
    I32WrapI64,
    I64ExtendI32S,
    I64ExtendI32U,
    I32Extend8S,
    I32Extend16S,
    I64Extend8S,
    I64Extend16S,
    I64Extend32S,
    I64Const(u64),
    I32Clz,
    I32Ctz,
    I32Popcnt,
    I64Clz,
    I64Ctz,
    I64Popcnt,
    Select,
    IntegerLoad(IntegerLoadKind, MemArg),
    IntegerStore(IntegerStoreKind, MemArg),
    I32Load(MemArg),
    I32Store(MemArg),
    GlobalGet(nat),
    GlobalSet(nat),
    Drop,
    If(nat),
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
    Unreachable,
    IntegerDivisionByZero,
    IntegerOverflow,
    MemoryOutOfBounds,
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
pub open spec fn i32_sub(left: u32, right: u32) -> u32 {
    (((left as int) - (right as int)) % 4294967296) as u32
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
                match i32_numeric_result(op, left, right) {
                    I32NumericResult::Value(value) => advance(frame, prefix.push(Value::I32(value))),
                    I32NumericResult::Trap(kind) => Transition::Trap(kind, frame.store),
                    I32NumericResult::Invalid => Transition::Invalid,
                }
            },
            (Value::I64(left), Value::I64(right)) => {
                let prefix = frame.stack.subrange(0, (len - 2) as int);
                match i64_numeric_result(op, left, right) {
                    I64NumericResult::Value(value) => advance(frame, prefix.push(Value::I64(value))),
                    I64NumericResult::Trap(kind) => Transition::Trap(kind, frame.store),
                    I64NumericResult::Invalid => Transition::Invalid,
                }
            },
            _ => Transition::Invalid,
        }
    }
}

// The effective address is mathematical addition. Memory32 and memory64
// differ in the width of the decoded index and memarg offset. Neither
// addition nor the four-byte range check wraps.
pub open spec fn address_value(value: Value, ty: ValueType) -> Option<nat> {
    match (value, ty) {
        (Value::I32(v), ValueType::I32) => Some(v as nat),
        (Value::I64(v), ValueType::I64) => Some(v as nat),
        _ => None,
    }
}

pub open spec fn valid_memory_arg(bytes: Seq<u8>, arg: MemArg) -> bool {
    match arg.address_type {
        ValueType::I32 => arg.offset < 4294967296 && bytes.len() <= 4294967296,
        ValueType::I64 => arg.offset < 18446744073709551616 && bytes.len() <= 18446744073709551616,
    }
}

pub open spec fn load_le_i32(bytes: Seq<u8>, start: nat) -> Option<u32> {
    if start + 4 > bytes.len() {
        None
    } else {
        let a = start as int;
        Some(
            (bytes[a] as u32)
            | ((bytes[a + 1] as u32) << 8u32)
            | ((bytes[a + 2] as u32) << 16u32)
            | ((bytes[a + 3] as u32) << 24u32)
        )
    }
}

pub open spec fn store_le_i32(bytes: Seq<u8>, start: nat, value: u32) -> Option<Seq<u8>> {
    if start + 4 > bytes.len() {
        None
    } else {
        let a = start as int;
        Some(bytes
            .update(a, value as u8)
            .update(a + 1, (value >> 8u32) as u8)
            .update(a + 2, (value >> 16u32) as u8)
            .update(a + 3, (value >> 24u32) as u8))
    }
}

pub open spec fn execute_load(frame: Frame, arg: MemArg) -> Transition {
    if frame.stack.len() < 1 || arg.memory >= frame.store.memories.len() {
        Transition::Invalid
    } else {
        let bytes = frame.store.memories[arg.memory as int];
        if !valid_memory_arg(bytes, arg) {
            Transition::Invalid
        } else {
            let top = (frame.stack.len() - 1) as int;
            match address_value(frame.stack[top], arg.address_type) {
                None => Transition::Invalid,
                Some(base) => match load_le_i32(bytes, base + arg.offset) {
                    None => Transition::Trap(TrapKind::MemoryOutOfBounds, frame.store),
                    Some(value) => advance(
                        frame,
                        frame.stack.subrange(0, top).push(Value::I32(value)),
                    ),
                },
            }
        }
    }
}

pub open spec fn execute_store(frame: Frame, arg: MemArg) -> Transition {
    if frame.stack.len() < 2 || arg.memory >= frame.store.memories.len() {
        Transition::Invalid
    } else {
        let bytes = frame.store.memories[arg.memory as int];
        let addr_index = (frame.stack.len() - 2) as int;
        let value_index = (frame.stack.len() - 1) as int;
        if !valid_memory_arg(bytes, arg) {
            Transition::Invalid
        } else {
            match (address_value(frame.stack[addr_index], arg.address_type), frame.stack[value_index]) {
                (Some(base), Value::I32(value)) => match store_le_i32(bytes, base + arg.offset, value) {
                    None => Transition::Trap(TrapKind::MemoryOutOfBounds, frame.store),
                    Some(written) => Transition::Next(Frame {
                        pc: frame.pc + 1,
                        stack: frame.stack.subrange(0, addr_index),
                        store: Store {
                            memories: frame.store.memories.update(arg.memory as int, written),
                            ..frame.store
                        },
                        ..frame
                    }),
                },
                _ => Transition::Invalid,
            }
        }
    }
}

pub open spec fn execute_global_get(frame: Frame, index: nat) -> Transition {
    if index >= frame.store.globals.len() {
        Transition::Invalid
    } else {
        advance(frame, frame.stack.push(frame.store.globals[index as int].value))
    }
}

pub open spec fn execute_global_set(frame: Frame, index: nat) -> Transition {
    if index >= frame.store.globals.len() || frame.stack.len() == 0 {
        Transition::Invalid
    } else {
        let top = (frame.stack.len() - 1) as int;
        let global = frame.store.globals[index as int];
        let value = frame.stack[top];
        if !global.mutable || value_type(global.value) != value_type(value) {
            Transition::Invalid
        } else {
            Transition::Next(Frame {
                pc: frame.pc + 1,
                stack: frame.stack.subrange(0, top),
                store: Store {
                    globals: frame.store.globals.update(index as int, Global { value, ..global }),
                    ..frame.store
                },
                ..frame
            })
        }
    }
}

pub open spec fn wasm_step(function: Function, frame: Frame) -> Transition {
    if frame.pc >= function.code.len() {
        Transition::Invalid
    } else {
        match function.code[frame.pc as int] {
            Instr::ExtraControl(op) => execute_extra_control(function, frame, op),
            Instr::BulkMemory(op) => execute_bulk_memory(frame, op),
            Instr::LocalGet(index) => if index < frame.locals.len()
                && index < function.local_types.len()
                && value_type(frame.locals[index as int]) == function.local_types[index as int]
            {
                advance(frame, frame.stack.push(frame.locals[index as int]))
            } else {
                Transition::Invalid
            },
            Instr::LocalSet(index) => if index < frame.locals.len()
                && index < function.local_types.len()
                && frame.stack.len() > 0
            {
                let top = (frame.stack.len() - 1) as int;
                let value = frame.stack[top];
                if value_type(value) == function.local_types[index as int] {
                    Transition::Next(Frame {
                        pc: frame.pc + 1,
                        stack: frame.stack.subrange(0, top),
                        locals: frame.locals.update(index as int, value),
                        ..frame
                    })
                } else {
                    Transition::Invalid
                }
            } else {
                Transition::Invalid
            },
            Instr::I32Const(value) => advance(frame, frame.stack.push(Value::I32(value))),
            Instr::I64Const(value) => advance(frame, frame.stack.push(Value::I64(value))),
            Instr::I32Eqz | Instr::I64Eqz | Instr::I32WrapI64 | Instr::I64ExtendI32S | Instr::I64ExtendI32U
            | Instr::I32Extend8S | Instr::I32Extend16S | Instr::I64Extend8S | Instr::I64Extend16S | Instr::I64Extend32S
            | Instr::I32Clz | Instr::I32Ctz | Instr::I32Popcnt
            | Instr::I64Clz | Instr::I64Ctz | Instr::I64Popcnt =>
                integer_unary(frame, function.code[frame.pc as int]),
            Instr::I32Eq | Instr::I32Ne | Instr::I32LtS | Instr::I32LtU | Instr::I32GtS
            | Instr::I32GtU | Instr::I32LeS | Instr::I32LeU | Instr::I32GeS | Instr::I32GeU
            | Instr::I64Eq | Instr::I64Ne | Instr::I64LtS | Instr::I64LtU | Instr::I64GtS
            | Instr::I64GtU | Instr::I64LeS | Instr::I64LeU | Instr::I64GeS | Instr::I64GeU =>
                integer_compare(frame, function.code[frame.pc as int]),
            Instr::I32Add | Instr::I32Sub | Instr::I32And | Instr::I32Mul | Instr::I32Rotl | Instr::I32DivU
            | Instr::I32DivS | Instr::I32RemU | Instr::I32RemS | Instr::I32Or | Instr::I32Xor
            | Instr::I32Shl | Instr::I32ShrU | Instr::I32ShrS | Instr::I32Rotr
            | Instr::I64Add | Instr::I64Sub | Instr::I64And | Instr::I64Mul | Instr::I64Rotl | Instr::I64DivU
            | Instr::I64DivS | Instr::I64RemU | Instr::I64RemS | Instr::I64Or | Instr::I64Xor
            | Instr::I64Shl | Instr::I64ShrU | Instr::I64ShrS | Instr::I64Rotr =>
                binary(frame, function.code[frame.pc as int]),
            Instr::IntegerLoad(kind, arg) => execute_integer_load(frame, kind, arg),
            Instr::IntegerStore(kind, arg) => execute_integer_store(frame, kind, arg),
            Instr::I32Load(arg) => execute_load(frame, arg),
            Instr::I32Store(arg) => execute_store(frame, arg),
            Instr::GlobalGet(index) => execute_global_get(frame, index),
            Instr::GlobalSet(index) => execute_global_set(frame, index),
            Instr::Select => execute_select(frame),
            Instr::Drop => if frame.stack.len() == 0 {
                Transition::Invalid
            } else {
                advance(frame, frame.stack.subrange(0, (frame.stack.len() - 1) as int))
            },
            Instr::If(else_pc) => if frame.stack.len() == 0 || else_pc >= function.code.len() {
                Transition::Invalid
            } else {
                let top = (frame.stack.len() - 1) as int;
                match frame.stack[top] {
                    Value::I32(condition) => Transition::Next(Frame {
                        pc: if condition != 0u32 { frame.pc + 1 } else { else_pc },
                        stack: frame.stack.subrange(0, top),
                        ..frame
                    }),
                    _ => Transition::Invalid,
                }
            },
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

pub proof fn lemma_little_endian_roundtrip(bytes: Seq<u8>, start: nat, value: u32)
    requires start + 4 <= bytes.len(),
    ensures match store_le_i32(bytes, start, value) {
        Some(written) => written.len() == bytes.len()
            && load_le_i32(written, start) == Some(value)
            && forall |i: int| 0 <= i < bytes.len()
                && (i < start || i >= start + 4) ==> #[trigger] written[i] == bytes[i],
        None => false,
    },
{
    let a = start as int;
    let written = bytes
        .update(a, value as u8)
        .update(a + 1, (value >> 8u32) as u8)
        .update(a + 2, (value >> 16u32) as u8)
        .update(a + 3, (value >> 24u32) as u8);
    assert(store_le_i32(bytes, start, value) == Some(written));
    assert(written.len() == bytes.len());
    assert(written[a] == value as u8);
    assert(written[a + 1] == (value >> 8u32) as u8);
    assert(written[a + 2] == (value >> 16u32) as u8);
    assert(written[a + 3] == (value >> 24u32) as u8);
    assert(
        ((value as u8) as u32)
        | (((value >> 8u32) as u8 as u32) << 8u32)
        | (((value >> 16u32) as u8 as u32) << 16u32)
        | (((value >> 24u32) as u8 as u32) << 24u32)
        == value
    ) by (bit_vector);
    assert(load_le_i32(written, start) == Some(value));
    assert forall |i: int| 0 <= i < bytes.len()
        && (i < start || i >= start + 4) implies written[i] == bytes[i] by {
        assert(i != a && i != a + 1 && i != a + 2 && i != a + 3);
    }
}

pub proof fn lemma_load_oob(frame: Frame, arg: MemArg, base: nat)
    requires
        frame.stack.len() >= 1,
        arg.memory < frame.store.memories.len(),
        valid_memory_arg(frame.store.memories[arg.memory as int], arg),
        address_value(frame.stack[(frame.stack.len() - 1) as int], arg.address_type) == Some(base),
        base + arg.offset + 4 > frame.store.memories[arg.memory as int].len(),
    ensures execute_load(frame, arg) == Transition::Trap(TrapKind::MemoryOutOfBounds, frame.store),
{
}

pub proof fn lemma_store_oob(frame: Frame, arg: MemArg, base: nat, value: u32)
    requires
        frame.stack.len() >= 2,
        arg.memory < frame.store.memories.len(),
        valid_memory_arg(frame.store.memories[arg.memory as int], arg),
        address_value(frame.stack[(frame.stack.len() - 2) as int], arg.address_type) == Some(base),
        frame.stack[(frame.stack.len() - 1) as int] == Value::I32(value),
        base + arg.offset + 4 > frame.store.memories[arg.memory as int].len(),
    ensures execute_store(frame, arg) == Transition::Trap(TrapKind::MemoryOutOfBounds, frame.store),
{
}

pub proof fn lemma_memory32_effective_address_no_wrap(bytes: Seq<u8>)
    requires bytes.len() <= 4294967296,
    ensures load_le_i32(bytes, 4294967295 + 1) == None,
        store_le_i32(bytes, 4294967295 + 1, 0u32) == None,
{
}

pub proof fn lemma_memory64_effective_address_no_wrap(bytes: Seq<u8>)
    requires bytes.len() <= 18446744073709551616,
    ensures load_le_i32(bytes, 18446744073709551615 + 1) == None,
        store_le_i32(bytes, 18446744073709551615 + 1, 0u32) == None,
{
}

pub proof fn lemma_successful_store(
    frame: Frame, arg: MemArg, base: nat, value: u32,
)
    requires
        frame.stack.len() >= 2,
        arg.memory < frame.store.memories.len(),
        valid_memory_arg(frame.store.memories[arg.memory as int], arg),
        address_value(frame.stack[(frame.stack.len() - 2) as int], arg.address_type) == Some(base),
        frame.stack[(frame.stack.len() - 1) as int] == Value::I32(value),
        base + arg.offset + 4 <= frame.store.memories[arg.memory as int].len(),
    ensures match execute_store(frame, arg) {
        Transition::Next(next) => next.store.globals == frame.store.globals
            && next.store.memories.len() == frame.store.memories.len()
            && next.locals == frame.locals
            && next.pc == frame.pc + 1
            && next.stack == frame.stack.subrange(0, (frame.stack.len() - 2) as int)
            && load_le_i32(next.store.memories[arg.memory as int], base + arg.offset) == Some(value)
            && forall |i:int| 0 <= i < frame.store.memories.len() && i != arg.memory
                ==> #[trigger] next.store.memories[i] == frame.store.memories[i],
        _ => false,
    },
{
    let bytes = frame.store.memories[arg.memory as int];
    lemma_little_endian_roundtrip(bytes, base + arg.offset, value);
    let written = store_le_i32(bytes, base + arg.offset, value).unwrap();
    let memories = frame.store.memories.update(arg.memory as int, written);
    assert(memories[arg.memory as int] == written);
    assert forall |i:int| 0 <= i < frame.store.memories.len() && i != arg.memory
        implies #[trigger] memories[i] == frame.store.memories[i] by {
    }
}

pub proof fn lemma_global_set_typed(frame: Frame, index: nat, value: Value)
    requires
        index < frame.store.globals.len(),
        frame.stack.len() > 0,
        frame.stack[(frame.stack.len() - 1) as int] == value,
        frame.store.globals[index as int].mutable,
        value_type(frame.store.globals[index as int].value) == value_type(value),
    ensures match execute_global_set(frame, index) {
        Transition::Next(next) => next.store.memories == frame.store.memories
            && next.store.globals.len() == frame.store.globals.len()
            && next.store.globals[index as int].value == value
            && next.store.globals[index as int].mutable
            && next.locals == frame.locals
            && next.pc == frame.pc + 1
            && next.stack == frame.stack.subrange(0, (frame.stack.len() - 1) as int)
            && forall |i:int| 0 <= i < frame.store.globals.len() && i != index
                ==> #[trigger] next.store.globals[i] == frame.store.globals[i],
        _ => false,
    },
{
    let global = frame.store.globals[index as int];
    let globals = frame.store.globals.update(index as int, Global { value, ..global });
    assert forall |i:int| 0 <= i < frame.store.globals.len() && i != index
        implies #[trigger] globals[i] == frame.store.globals[i] by {
    }
}

pub proof fn lemma_global_set_reject_immutable_or_wrong_type(frame: Frame, index: nat)
    requires
        index < frame.store.globals.len(),
        frame.stack.len() > 0,
        !frame.store.globals[index as int].mutable
        || value_type(frame.store.globals[index as int].value)
            != value_type(frame.stack[(frame.stack.len() - 1) as int]),
    ensures execute_global_set(frame, index) == Transition::Invalid,
{
}

pub open spec fn admitted_i32_binary(op: Instr) -> bool {
    match op {
        Instr::I32Add | Instr::I32Sub | Instr::I32And | Instr::I32Mul | Instr::I32Rotl | Instr::I32DivU => true,
        _ => false,
    }
}

pub open spec fn i32_binary_value(op: Instr, left: u32, right: u32) -> Option<u32> {
    match op {
        Instr::I32Add => Some(i32_add(left, right)),
        Instr::I32Sub => Some(i32_sub(left, right)),
        Instr::I32And => Some(i32_and(left, right)),
        Instr::I32Mul => Some(i32_mul(left, right)),
        Instr::I32Rotl => Some(i32_rotl(left, right)),
        Instr::I32DivU => if right == 0u32 { None } else {
            Some(((left as int) / (right as int)) as u32)
        },
        _ => None,
    }
}

pub open spec fn i32_binary_function(op: Instr) -> Function {
    Function {
        local_types: seq![ValueType::I32, ValueType::I32],
        results: seq![ValueType::I32],
        code: seq![Instr::LocalGet(0), Instr::LocalGet(1), op, Instr::End],
    }
}

pub open spec fn i32_binary_transition(op: Instr, left: u32, right: u32, store: Store) -> Transition {
    if !admitted_i32_binary(op) {
        Transition::Invalid
    } else {
        eval_steps(
            i32_binary_function(op),
            Frame {
                pc: 0,
                locals: seq![Value::I32(left), Value::I32(right)],
                stack: Seq::empty(),
                store,
            },
            4,
        )
    }
}

pub open spec fn wasm_i32_binary(op: Instr, left: u32, right: u32) -> Option<u32> {
    match i32_binary_transition(op, left, right, Store { memories: Seq::empty(), globals: Seq::empty() }) {
        Transition::Return(values, _) => if values.len() == 1 {
            match values[0] {
                Value::I32(v) => Some(v),
                _ => None,
            }
        } else { None },
        _ => None,
    }
}

pub proof fn lemma_i32_binary_transition(op: Instr, left: u32, right: u32, store: Store)
    requires admitted_i32_binary(op),
    ensures match i32_binary_value(op, left, right) {
        Some(value) => i32_binary_transition(op, left, right, store)
            == Transition::Return(seq![Value::I32(value)], store),
        None => i32_binary_transition(op, left, right, store)
            == Transition::Trap(TrapKind::IntegerDivisionByZero, store),
    },
{
    let f = i32_binary_function(op);
    let l = Value::I32(left);
    let r = Value::I32(right);
    let s0 = Frame { pc: 0, locals: seq![l, r], stack: Seq::empty(), store };
    let s1 = Frame { pc: 1, stack: seq![l], ..s0 };
    let s2 = Frame { pc: 2, stack: seq![l, r], ..s1 };
    assert(f.code.len() == 4);
    assert(s0.locals[0] == l && s0.locals[1] == r);
    assert(f.local_types[0] == ValueType::I32 && f.local_types[1] == ValueType::I32);
    assert(wasm_step(f, s0) == Transition::Next(s1));
    assert(s1.stack.push(r) =~= s2.stack);
    assert(wasm_step(f, s1) == Transition::Next(s2));
    assert(s2.stack[0] == l && s2.stack[1] == r);
    assert(s2.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    match i32_binary_value(op, left, right) {
        Some(value) => {
            let result = seq![Value::I32(value)];
            let s3 = Frame { pc: 3, stack: result, ..s2 };
            assert(wasm_step(f, s2) == Transition::Next(s3));
            assert(typed_values(s3.stack, f.results));
            assert(wasm_step(f, s3) == Transition::Return(result, store));
            assert(eval_steps(f, s3, 1) == Transition::Return(result, store));
            assert(eval_steps(f, s2, 2) == eval_steps(f, s3, 1));
        },
        None => {
            assert(wasm_step(f, s2) == Transition::Trap(TrapKind::IntegerDivisionByZero, store));
            assert(eval_steps(f, s2, 2) == Transition::Trap(TrapKind::IntegerDivisionByZero, store));
        },
    }
    assert(eval_steps(f, s1, 3) == eval_steps(f, s2, 2));
    assert(eval_steps(f, s0, 4) == eval_steps(f, s1, 3));
}

pub proof fn lemma_wasm_i32_binary(op: Instr, left: u32, right: u32)
    requires admitted_i32_binary(op),
    ensures wasm_i32_binary(op, left, right) == i32_binary_value(op, left, right),
{
    lemma_i32_binary_transition(op, left, right, Store { memories: Seq::empty(), globals: Seq::empty() });
}

pub proof fn lemma_i32_binary_add(left: u32, right: u32)
    ensures wasm_i32_binary(Instr::I32Add, left, right) == Some(i32_add(left, right)),
{
    lemma_wasm_i32_binary(Instr::I32Add, left, right);
}

pub proof fn lemma_i32_binary_div_zero(left: u32, store: Store)
    ensures i32_binary_transition(Instr::I32DivU, left, 0u32, store)
        == Transition::Trap(TrapKind::IntegerDivisionByZero, store),
{
    lemma_i32_binary_transition(Instr::I32DivU, left, 0u32, store);
}

// Exact source fixture:
// (func (param i32) (result i32)
//   (block (result i32) i32.const 41 local.get 0 br_if 0 drop i32.const 7))
// The structured block's end has no value operation. Its label carries
// one i32 to this function's End (CFG index 5). Deriving all such labels
// from arbitrary structured modules is still a separate compiler theorem.
pub open spec fn branch_function() -> Function {
    Function {
        local_types: seq![ValueType::I32],
        results: seq![ValueType::I32],
        code: seq![
            Instr::I32Const(41u32),
            Instr::LocalGet(0),
            Instr::BrIf(Label { target: 5, base: 0, types: seq![ValueType::I32] }),
            Instr::Drop,
            Instr::I32Const(7u32),
            Instr::End,
        ],
    }
}

pub open spec fn branch_transition(condition: u32, store: Store) -> Transition {
    eval_steps(
        branch_function(),
        Frame { pc: 0, locals: seq![Value::I32(condition)], stack: Seq::empty(), store },
        6,
    )
}

pub open spec fn wasm_br_if(condition: u32) -> Option<u32> {
    match branch_transition(condition, Store { memories: Seq::empty(), globals: Seq::empty() }) {
        Transition::Return(values, _) => if values.len() == 1 {
            match values[0] {
                Value::I32(v) => Some(v),
                _ => None,
            }
        } else { None },
        _ => None,
    }
}

pub proof fn lemma_br_if_transition(condition: u32, store: Store)
    ensures branch_transition(condition, store)
        == Transition::Return(seq![Value::I32(if condition != 0u32 { 41u32 } else { 7u32 })], store),
{
    let f = branch_function();
    let s0 = Frame { pc: 0, locals: seq![Value::I32(condition)], stack: Seq::empty(), store };
    let s1 = Frame { pc: 1, stack: seq![Value::I32(41u32)], ..s0 };
    let s2 = Frame { pc: 2, stack: seq![Value::I32(41u32), Value::I32(condition)], ..s1 };
    assert(f.code.len() == 6);
    assert(s0.stack.push(Value::I32(41u32)) =~= s1.stack);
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
        let s5 = Frame { pc: 5, stack: seq![Value::I32(7u32)], ..s4 };
        assert(wasm_step(f, s2) == Transition::Next(s3));
        assert(s3.stack.subrange(0, 0) =~= s4.stack);
        assert(wasm_step(f, s3) == Transition::Next(s4));
        assert(s4.stack.push(Value::I32(7u32)) =~= s5.stack);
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

pub proof fn lemma_wasm_br_if(condition: u32)
    ensures wasm_br_if(condition) == Some(if condition != 0u32 {41u32} else {7u32}),
{
    lemma_br_if_transition(condition, Store { memories: Seq::empty(), globals: Seq::empty() });
}

pub proof fn lemma_if_control(function: Function, frame: Frame, else_pc: nat, condition: u32)
    requires
        frame.pc < function.code.len(),
        function.code[frame.pc as int] == Instr::If(else_pc),
        else_pc < function.code.len(),
        frame.stack.len() > 0,
        frame.stack[(frame.stack.len() - 1) as int] == Value::I32(condition),
    ensures wasm_step(function, frame) == Transition::Next(Frame {
        pc: if condition != 0u32 { frame.pc + 1 } else { else_pc },
        stack: frame.stack.subrange(0, (frame.stack.len() - 1) as int),
        ..frame
    }),
{
}

pub proof fn lemma_br_if_control(function: Function, frame: Frame, label: Label, condition: u32)
    requires
        frame.pc < function.code.len(),
        function.code[frame.pc as int] == Instr::BrIf(label),
        frame.stack.len() > 0,
        frame.stack[(frame.stack.len() - 1) as int] == Value::I32(condition),
    ensures wasm_step(function, frame) == if condition != 0u32 {
        branch(
            Frame { stack: frame.stack.subrange(0, (frame.stack.len() - 1) as int), ..frame },
            label, function.code.len(),
        )
    } else {
        Transition::Next(Frame {
            pc: frame.pc + 1,
            stack: frame.stack.subrange(0, (frame.stack.len() - 1) as int),
            ..frame
        })
    },
{
}

// Proof-only composition of a finite small-step evaluation bound. A
// terminal source outcome short-circuits any unused unrolling bound.
pub proof fn lemma_eval_concat(function: Function, frame: Frame, first: nat, second: nat)
    ensures eval_steps(function, frame, first + second)
        == match eval_steps(function, frame, first) {
            Transition::Next(next) => eval_steps(function, next, second),
            terminal => terminal,
        },
    decreases first,
{
    if first > 0 {
        match wasm_step(function, frame) {
            Transition::Next(next) => {
                lemma_eval_concat(function, next, (first - 1) as nat, second);
            },
            _ => {},
        }
    }
}

// Exact source fixture (structured block/loop reduced to the stated CFG):
// i32.const 0 local.set 1
// block loop
//   local.get 0 i32.eqz br_if 1
//   local.get 1 i32.const 1 i32.add local.set 1
//   local.get 0 i32.const 1 i32.sub local.set 0 br 0
// end end local.get 1
// The loop-back label carries no operands to index 2. The outer-block
// label carries no operands to index 14. General CFG derivation is
// separate; this specification does not assume the Igata lowering.
pub open spec fn countdown_function() -> Function {
    Function {
        local_types: seq![ValueType::I32, ValueType::I32],
        results: seq![ValueType::I32],
        code: seq![
            Instr::I32Const(0u32),
            Instr::LocalSet(1),
            Instr::LocalGet(0),
            Instr::I32Eqz,
            Instr::BrIf(Label { target: 14, base: 0, types: Seq::empty() }),
            Instr::LocalGet(1),
            Instr::I32Const(1u32),
            Instr::I32Add,
            Instr::LocalSet(1),
            Instr::LocalGet(0),
            Instr::I32Const(1u32),
            Instr::I32Sub,
            Instr::LocalSet(0),
            Instr::Br(Label { target: 2, base: 0, types: Seq::empty() }),
            Instr::LocalGet(1),
            Instr::End,
        ],
    }
}

pub open spec fn countdown_head(remaining: u32, count: u32, store: Store) -> Frame {
    Frame {
        pc: 2,
        locals: seq![Value::I32(remaining), Value::I32(count)],
        stack: Seq::empty(),
        store,
    }
}

pub open spec fn countdown_initial(input: u32, store: Store) -> Frame {
    Frame { pc: 0, ..countdown_head(input, 0u32, store) }
}

pub open spec fn countdown_transition(input: u32, store: Store) -> Transition {
    eval_steps(countdown_function(), countdown_initial(input, store), 12 * (input as nat) + 7)
}

pub open spec fn wasm_countdown(input: u32) -> Option<u32> {
    match countdown_transition(input, Store { memories: Seq::empty(), globals: Seq::empty() }) {
        Transition::Return(values, _) => if values.len() == 1 {
            match values[0] {
                Value::I32(v) => Some(v),
                _ => None,
            }
        } else { None },
        _ => None,
    }
}

pub proof fn lemma_countdown_init(input: u32, store: Store)
    ensures eval_steps(countdown_function(), countdown_initial(input, store), 2)
        == Transition::Next(countdown_head(input, 0u32, store)),
{
    let f = countdown_function();
    let s0 = countdown_initial(input, store);
    let s1 = Frame { pc: 1, stack: seq![Value::I32(0u32)], ..s0 };
    let s2 = countdown_head(input, 0u32, store);
    assert(s0.stack.push(Value::I32(0u32)) =~= s1.stack);
    assert(wasm_step(f, s0) == Transition::Next(s1));
    assert(s1.locals.update(1, Value::I32(0u32)) =~= s2.locals);
    assert(s1.stack.subrange(0, 0) =~= s2.stack);
    assert(wasm_step(f, s1) == Transition::Next(s2));
    assert(eval_steps(f, s2, 0) == Transition::Next(s2));
    assert(eval_steps(f, s1, 1) == eval_steps(f, s2, 0));
    assert(eval_steps(f, s0, 2) == eval_steps(f, s1, 1));
}

// Factor exact source CFG paths so adding unrelated opcodes does not
// expand every loop proof into one large SMT obligation. All public
// step counts and source results are preserved by lemma_eval_concat.
pub open spec fn countdown_exit_frame(count: u32, store: Store) -> Frame {
    Frame { pc: 14, locals: seq![Value::I32(0u32), Value::I32(count)], stack: Seq::empty(), store }
}

proof fn lemma_countdown_exit_guard(count: u32, store: Store)
    ensures eval_steps(countdown_function(), countdown_head(0u32, count, store), 3)
        == Transition::Next(countdown_exit_frame(count, store)),
{
    let f = countdown_function();
    let s0 = countdown_head(0u32, count, store);
    let s1 = Frame { pc: 3, stack: seq![Value::I32(0u32)], ..s0 };
    let s2 = Frame { pc: 4, stack: seq![Value::I32(1u32)], ..s1 };
    let s3 = Frame { pc: 14, stack: Seq::empty(), ..s2 };
    assert(s0.stack.push(s0.locals[0]) =~= s1.stack);
    assert(wasm_step(f, s0) == Transition::Next(s1));
    assert(s1.stack.subrange(0, 0).push(Value::I32(1u32)) =~= s2.stack);
    assert(wasm_step(f, s1) == Transition::Next(s2));
    let label = Label { target: 14, base: 0, types: Seq::empty() };
    let popped = Frame { stack: Seq::empty(), ..s2 };
    assert(s2.stack.subrange(0, 0) =~= popped.stack);
    assert(typed_values(popped.stack, label.types));
    lemma_branch_transfer(popped, label, f.code.len());
    assert(popped.stack.subrange(0, 0) + popped.stack.subrange(0, 0) =~= s3.stack);
    assert(wasm_step(f, s2) == Transition::Next(s3));

    assert(s3 == countdown_exit_frame(count, store));
    assert(eval_steps(f, s3, 0) == Transition::Next(s3));
    assert(eval_steps(f, s2, 1) == eval_steps(f, s3, 0));
    assert(eval_steps(f, s1, 2) == eval_steps(f, s2, 1));
    assert(eval_steps(f, s0, 3) == eval_steps(f, s1, 2));
}

proof fn lemma_countdown_exit_return(count: u32, store: Store)
    ensures eval_steps(countdown_function(), countdown_exit_frame(count, store), 2)
        == Transition::Return(seq![Value::I32(count)], store),
{
    let f = countdown_function();
    let s3 = countdown_exit_frame(count, store);
    let s4 = Frame { pc: 15, stack: seq![Value::I32(count)], ..s3 };
    assert(s3.stack.push(s3.locals[1]) =~= s4.stack);
    assert(wasm_step(f, s3) == Transition::Next(s4));
    assert(typed_values(s4.stack, f.results));
    assert(wasm_step(f, s4) == Transition::Return(seq![Value::I32(count)], store));
    assert(eval_steps(f, s4, 1) == Transition::Return(seq![Value::I32(count)], store));
    assert(eval_steps(f, s3, 2) == eval_steps(f, s4, 1));

}

pub proof fn lemma_countdown_exit(count: u32, store: Store)
    ensures eval_steps(countdown_function(), countdown_head(0u32, count, store), 5)
        == Transition::Return(seq![Value::I32(count)], store),
{
    lemma_countdown_exit_guard(count, store);
    lemma_countdown_exit_return(count, store);
    lemma_eval_concat(countdown_function(), countdown_head(0u32, count, store), 3, 2);
}

pub open spec fn countdown_after_test(remaining: u32, count: u32, store: Store) -> Frame {
    Frame { pc: 5, locals: seq![Value::I32(remaining), Value::I32(count)], stack: Seq::empty(), store }
}

pub open spec fn countdown_after_increment(remaining: u32, count: u32, store: Store) -> Frame {
    Frame { pc: 9, locals: seq![Value::I32(remaining), Value::I32(count)], stack: Seq::empty(), store }
}

proof fn lemma_countdown_nonzero_guard(remaining: u32, count: u32, store: Store)
    requires remaining > 0u32,
    ensures eval_steps(countdown_function(), countdown_head(remaining, count, store), 3)
        == Transition::Next(countdown_after_test(remaining, count, store)),
{
    let f = countdown_function();
    let r = Value::I32(remaining);
    let s0 = countdown_head(remaining, count, store);
    let s1 = Frame { pc: 3, stack: seq![r], ..s0 };
    let s2 = Frame { pc: 4, stack: seq![Value::I32(0u32)], ..s1 };
    let s3 = Frame { pc: 5, stack: Seq::empty(), ..s2 };
    assert(s0.stack.push(s0.locals[0]) =~= s1.stack);
    assert(wasm_step(f, s0) == Transition::Next(s1));
    assert(s1.stack.subrange(0, 0).push(Value::I32(0u32)) =~= s2.stack);
    assert(wasm_step(f, s1) == Transition::Next(s2));
    assert(s2.stack.subrange(0, 0) =~= s3.stack);
    assert(wasm_step(f, s2) == Transition::Next(s3));

    assert(s3 == countdown_after_test(remaining, count, store));
    assert(eval_steps(f, s3, 0) == Transition::Next(s3));
    assert(eval_steps(f, s2, 1) == eval_steps(f, s3, 0));
    assert(eval_steps(f, s1, 2) == eval_steps(f, s2, 1));
    assert(eval_steps(f, s0, 3) == eval_steps(f, s1, 2));
}

proof fn lemma_countdown_increment_value(remaining: u32, count: u32, store: Store)
    requires count < 4294967295u32,
    ensures eval_steps(countdown_function(), countdown_after_test(remaining, count, store), 4)
        == Transition::Next(countdown_after_increment(remaining, ((count as int) + 1) as u32, store)),
{
    let f = countdown_function();
    let r = Value::I32(remaining);
    let c = Value::I32(count);
    let next_count = ((count as int) + 1) as u32;
    let nc = Value::I32(next_count);
    assert(0 <= (count as int) + 1 < 4294967296);
    assert(((count as int) + 1) % 4294967296 == (count as int) + 1);
    assert(i32_add(count, 1u32) == next_count);

    let s3 = countdown_after_test(remaining, count, store);
    let s4 = Frame { pc: 6, stack: seq![c], ..s3 };
    let s5 = Frame { pc: 7, stack: seq![c, Value::I32(1u32)], ..s4 };
    let s6 = Frame { pc: 8, stack: seq![nc], ..s5 };
    let s7 = Frame { pc: 9, locals: seq![r, nc], stack: Seq::empty(), ..s6 };
    assert(s3.stack.push(s3.locals[1]) =~= s4.stack);
    assert(wasm_step(f, s3) == Transition::Next(s4));
    assert(s4.stack.push(Value::I32(1u32)) =~= s5.stack);
    assert(wasm_step(f, s4) == Transition::Next(s5));
    assert(s5.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    assert(wasm_step(f, s5) == Transition::Next(s6));
    assert(s6.locals.update(1, nc) =~= s7.locals);
    assert(s6.stack.subrange(0, 0) =~= s7.stack);
    assert(wasm_step(f, s6) == Transition::Next(s7));

    assert(s7 == countdown_after_increment(remaining, next_count, store));
    assert(eval_steps(f, s7, 0) == Transition::Next(s7));
    assert(eval_steps(f, s6, 1) == eval_steps(f, s7, 0));
    assert(eval_steps(f, s5, 2) == eval_steps(f, s6, 1));
    assert(eval_steps(f, s4, 3) == eval_steps(f, s5, 2));
    assert(eval_steps(f, s3, 4) == eval_steps(f, s4, 3));

}

proof fn lemma_countdown_increment(remaining: u32, count: u32, store: Store)
    requires remaining > 0u32, (remaining as int) + (count as int) <= 4294967295,
    ensures eval_steps(countdown_function(), countdown_head(remaining, count, store), 7)
        == Transition::Next(countdown_after_increment(remaining, ((count as int) + 1) as u32, store)),
{
    lemma_countdown_nonzero_guard(remaining, count, store);
    lemma_countdown_increment_value(remaining, count, store);
    lemma_eval_concat(countdown_function(), countdown_head(remaining, count, store), 3, 4);
}

pub open spec fn countdown_before_backedge(remaining: u32, count: u32, store: Store) -> Frame {
    Frame { pc: 13, locals: seq![Value::I32(remaining), Value::I32(count)], stack: Seq::empty(), store }
}

proof fn lemma_countdown_decrement_value(remaining: u32, count: u32, store: Store)
    requires remaining > 0u32,
    ensures eval_steps(countdown_function(), countdown_after_increment(remaining, count, store), 4)
        == Transition::Next(countdown_before_backedge(((remaining as int) - 1) as u32, count, store)),
{
    let f = countdown_function();
    let r = Value::I32(remaining);
    let nc = Value::I32(count);
    let next_remaining = ((remaining as int) - 1) as u32;
    let nr = Value::I32(next_remaining);
    assert(0 <= (remaining as int) - 1 < 4294967296);
    assert(((remaining as int) - 1) % 4294967296 == (remaining as int) - 1);
    assert(i32_sub(remaining, 1u32) == next_remaining);
    let s7 = countdown_after_increment(remaining, count, store);
    let s8 = Frame { pc: 10, stack: seq![r], ..s7 };
    let s9 = Frame { pc: 11, stack: seq![r, Value::I32(1u32)], ..s8 };
    let s10 = Frame { pc: 12, stack: seq![nr], ..s9 };
    let s11 = Frame { pc: 13, locals: seq![nr, nc], stack: Seq::empty(), ..s10 };
    assert(s7.stack.push(s7.locals[0]) =~= s8.stack);
    assert(wasm_step(f, s7) == Transition::Next(s8));
    assert(s8.stack.push(Value::I32(1u32)) =~= s9.stack);
    assert(wasm_step(f, s8) == Transition::Next(s9));
    assert(s9.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    assert(wasm_step(f, s9) == Transition::Next(s10));
    assert(s10.locals.update(0, nr) =~= s11.locals);
    assert(s10.stack.subrange(0, 0) =~= s11.stack);
    assert(wasm_step(f, s10) == Transition::Next(s11));

    assert(s11 == countdown_before_backedge(next_remaining, count, store));
    assert(eval_steps(f, s11, 0) == Transition::Next(s11));
    assert(eval_steps(f, s10, 1) == eval_steps(f, s11, 0));
    assert(eval_steps(f, s9, 2) == eval_steps(f, s10, 1));
    assert(eval_steps(f, s8, 3) == eval_steps(f, s9, 2));
    assert(eval_steps(f, s7, 4) == eval_steps(f, s8, 3));
}

proof fn lemma_countdown_backedge(remaining: u32, count: u32, store: Store)
    ensures eval_steps(countdown_function(), countdown_before_backedge(remaining, count, store), 1)
        == Transition::Next(countdown_head(remaining, count, store)),
{
    let f = countdown_function();
    let s11 = countdown_before_backedge(remaining, count, store);
    let s12 = countdown_head(remaining, count, store);
    let label = Label { target: 2, base: 0, types: Seq::empty() };
    assert(typed_values(s11.stack, label.types));
    lemma_branch_transfer(s11, label, f.code.len());
    assert(s11.stack.subrange(0, 0) + s11.stack.subrange(0, 0) =~= s12.stack);
    assert(wasm_step(f, s11) == Transition::Next(s12));

    assert(eval_steps(f, s12, 0) == Transition::Next(s12));
    assert(eval_steps(f, s11, 1) == eval_steps(f, s12, 0));

}

proof fn lemma_countdown_decrement(remaining: u32, count: u32, store: Store)
    requires remaining > 0u32,
    ensures eval_steps(countdown_function(), countdown_after_increment(remaining, count, store), 5)
        == Transition::Next(countdown_head(((remaining as int) - 1) as u32, count, store)),
{
    let next_remaining = ((remaining as int) - 1) as u32;
    lemma_countdown_decrement_value(remaining, count, store);
    lemma_countdown_backedge(next_remaining, count, store);
    lemma_eval_concat(countdown_function(), countdown_after_increment(remaining, count, store), 4, 1);
}

pub proof fn lemma_countdown_iteration(remaining: u32, count: u32, store: Store)
    requires remaining > 0u32, (remaining as int) + (count as int) <= 4294967295,
    ensures eval_steps(countdown_function(), countdown_head(remaining, count, store), 12)
        == Transition::Next(countdown_head(((remaining as int) - 1) as u32, ((count as int) + 1) as u32, store)),
{
    let next_count = ((count as int) + 1) as u32;
    lemma_countdown_increment(remaining, count, store);
    lemma_countdown_decrement(remaining, next_count, store);
    lemma_eval_concat(countdown_function(), countdown_head(remaining, count, store), 7, 5);
}

// Loop invariant: count + remaining stays constant in mathematical
// integers, is at most u32::MAX, and the arbitrary store is unchanged.
// The well-founded recursion is over remaining, not a guessed finite
// test bound. Evaluation steps are not Igata's resource fuel.
pub proof fn lemma_countdown_from(remaining: u32, count: u32, store: Store)
    requires (remaining as int) + (count as int) <= 4294967295,
    ensures eval_steps(countdown_function(), countdown_head(remaining, count, store), 12 * (remaining as nat) + 5)
        == Transition::Return(seq![Value::I32(((remaining as int) + (count as int)) as u32)], store),
    decreases remaining,
{
    if remaining == 0u32 {
        lemma_countdown_exit(count, store);
    } else {
        let next_remaining = ((remaining as int) - 1) as u32;
        let next_count = ((count as int) + 1) as u32;
        assert(next_remaining as int == (remaining as int) - 1);
        assert(next_count as int == (count as int) + 1);
        assert((next_remaining as int) + (next_count as int) == (remaining as int) + (count as int));
        assert(next_remaining < remaining);
        lemma_countdown_iteration(remaining, count, store);
        lemma_countdown_from(next_remaining, next_count, store);
        lemma_eval_concat(
            countdown_function(), countdown_head(remaining, count, store),
            12, 12 * (next_remaining as nat) + 5,
        );
    }
}

pub proof fn lemma_countdown_transition(input: u32, store: Store)
    ensures countdown_transition(input, store) == Transition::Return(seq![Value::I32(input)], store),
{
    lemma_countdown_init(input, store);
    lemma_countdown_from(input, 0u32, store);
    lemma_eval_concat(countdown_function(), countdown_initial(input, store), 2, 12 * (input as nat) + 5);
}

pub proof fn lemma_wasm_countdown(input: u32)
    ensures wasm_countdown(input) == Some(input),
{
    lemma_countdown_transition(input, Store { memories: Seq::empty(), globals: Seq::empty() });
}

pub proof fn lemma_local_set_typed(function: Function, frame: Frame, index: nat, value: Value)
    requires
        frame.pc < function.code.len(),
        function.code[frame.pc as int] == Instr::LocalSet(index),
        index < frame.locals.len(),
        index < function.local_types.len(),
        frame.stack.len() > 0,
        frame.stack[(frame.stack.len() - 1) as int] == value,
        value_type(value) == function.local_types[index as int],
    ensures wasm_step(function, frame) == Transition::Next(Frame {
        pc: frame.pc + 1,
        stack: frame.stack.subrange(0, (frame.stack.len() - 1) as int),
        locals: frame.locals.update(index as int, value),
        ..frame
    }),
{
}

pub proof fn lemma_i32_eqz(function: Function, frame: Frame, input: u32)
    requires
        frame.pc < function.code.len(),
        function.code[frame.pc as int] == Instr::I32Eqz,
        frame.stack.len() > 0,
        frame.stack[(frame.stack.len() - 1) as int] == Value::I32(input),
    ensures wasm_step(function, frame) == Transition::Next(Frame {
        pc: frame.pc + 1,
        stack: frame.stack.subrange(0, (frame.stack.len() - 1) as int)
            .push(Value::I32(if input == 0u32 { 1u32 } else { 0u32 })),
        ..frame
    }),
{
}

// Independent semantic contracts for selected actual expression-reducer
// cases in src/lower/expressions.rs::reduce. This classifier is a proof-side
// contract for those *preconditions*, not the executable rule selector.
// Constant-constant folding and other instructions need separate proofs.
pub ghost enum SourceReduction {
    Keep,
    PassLeft,
    PassRight,
    Constant(u32),
}

// literal_left is true when the known literal is the left operand.
pub open spec fn i32_literal_reduction(op: Instr, literal: u32, literal_left: bool) -> SourceReduction {
    let pass_other = if literal_left { SourceReduction::PassRight } else { SourceReduction::PassLeft };
    match op {
        Instr::I32Add => if literal == 0u32 { pass_other } else { SourceReduction::Keep },
        Instr::I32Sub => if !literal_left && literal == 0u32 {
            SourceReduction::PassLeft
        } else { SourceReduction::Keep },
        Instr::I32Mul => if literal == 0u32 {
            SourceReduction::Constant(0u32)
        } else if literal == 1u32 {
            pass_other
        } else { SourceReduction::Keep },
        Instr::I32And => if literal == 0u32 {
            SourceReduction::Constant(0u32)
        } else if literal == 0xffff_ffffu32 {
            pass_other
        } else { SourceReduction::Keep },
        Instr::I32DivU => if !literal_left && literal == 1u32 {
            SourceReduction::PassLeft
        } else { SourceReduction::Keep },
        Instr::I32Rotl => if !literal_left && (literal & 31u32) == 0u32 {
            SourceReduction::PassLeft
        } else if literal_left && literal == 0u32 {
            SourceReduction::Constant(0u32)
        } else { SourceReduction::Keep },
        _ => SourceReduction::Keep,
    }
}

// The actual reducer's "same" case must be justified by a live slot/word
// identity invariant. Here that hypothesis is explicit source equality.
pub open spec fn i32_equal_operand_reduction(op: Instr) -> SourceReduction {
    match op {
        Instr::I32Sub => SourceReduction::Constant(0u32),
        Instr::I32And => SourceReduction::PassLeft,
        _ => SourceReduction::Keep,
    }
}

pub open spec fn apply_i32_reduction(op: Instr, decision: SourceReduction, left: u32, right: u32) -> Option<u32> {
    match decision {
        SourceReduction::Keep => i32_binary_value(op, left, right),
        SourceReduction::PassLeft => Some(left),
        SourceReduction::PassRight => Some(right),
        SourceReduction::Constant(value) => Some(value),
    }
}

pub proof fn lemma_i32_literal_identities(value: u32, shift: u32)
    ensures
        i32_add(value, 0u32) == value,
        i32_add(0u32, value) == value,
        i32_sub(value, 0u32) == value,
        i32_sub(value, value) == 0u32,
        i32_mul(value, 0u32) == 0u32,
        i32_mul(0u32, value) == 0u32,
        i32_mul(value, 1u32) == value,
        i32_mul(1u32, value) == value,
        i32_and(value, 0u32) == 0u32,
        i32_and(0u32, value) == 0u32,
        i32_and(value, 0xffff_ffffu32) == value,
        i32_and(0xffff_ffffu32, value) == value,
        i32_and(value, value) == value,
        shift & 31u32 == 0u32 ==> i32_rotl(value, shift) == value,
        i32_rotl(0u32, shift) == 0u32,
        i32_binary_value(Instr::I32DivU, value, 1u32) == Some(value),
{
    assert((value as int) % 4294967296 == value as int) by (nonlinear_arith);
    assert(value & 0u32 == 0u32) by (bit_vector);
    assert(0u32 & value == 0u32) by (bit_vector);
    assert(value & 0xffff_ffffu32 == value) by (bit_vector);
    assert(0xffff_ffffu32 & value == value) by (bit_vector);
    assert(value & value == value) by (bit_vector);
    assert((shift & 31u32) <= 31u32) by (bit_vector);
    let n = shift & 31u32;
    if n != 0u32 {
        assert(1 <= 32 - (n as int) && 32 - (n as int) < 32);
        let complement = (32 - n as int) as u32;
        assert(0u32 << n == 0u32) by (bit_vector);
        assert(0u32 >> complement == 0u32) by (bit_vector);
        assert(i32_rotl(0u32, shift) == (0u32 << n) | (0u32 >> complement));
        assert(0u32 | 0u32 == 0u32) by (bit_vector);
    } else {
        assert(i32_rotl(0u32, shift) == 0u32);
    }
}

pub proof fn lemma_i32_literal_reduction_sound(op: Instr, literal: u32, other: u32, literal_left: bool)
    requires admitted_i32_binary(op),
    ensures apply_i32_reduction(
        op, i32_literal_reduction(op, literal, literal_left),
        if literal_left { literal } else { other },
        if literal_left { other } else { literal },
    ) == i32_binary_value(
        op,
        if literal_left { literal } else { other },
        if literal_left { other } else { literal },
    ),
{
    lemma_i32_literal_identities(other, literal);
    lemma_i32_literal_identities(literal, other);
}

pub proof fn lemma_i32_equal_reduction_sound(op: Instr, left: u32, right: u32)
    requires admitted_i32_binary(op), left == right,
    ensures apply_i32_reduction(op, i32_equal_operand_reduction(op), left, right)
        == i32_binary_value(op, left, right),
{
    lemma_i32_literal_identities(left, right);
}

pub ghost enum MeteredValue {
    Return(u32, nat),
    Trap(TrapKind, nat),
}

// The caller supplies the original checkpoint cost, which both sides
// must use. Proving that the executable emitter retains that original
// cost (and performs no additional observable work) is a separate VC.
pub open spec fn meter_i32_result(
    value: Option<u32>, fuel: nat, original_cost: nat,
    cancelled: bool, deadline_expired: bool,
) -> MeteredValue {
    match checkpoint(fuel, original_cost, cancelled, deadline_expired) {
        MeterResult::Trap(kind, remaining) => MeteredValue::Trap(kind, remaining),
        MeterResult::Ok(remaining) => match value {
            Some(v) => MeteredValue::Return(v, remaining),
            None => MeteredValue::Trap(TrapKind::IntegerDivisionByZero, remaining),
        },
    }
}

pub proof fn lemma_i32_literal_reduction_metered(
    op: Instr, literal: u32, other: u32, literal_left: bool,
    fuel: nat, original_cost: nat, cancelled: bool, deadline_expired: bool,
)
    requires admitted_i32_binary(op),
    ensures meter_i32_result(
        apply_i32_reduction(
            op, i32_literal_reduction(op, literal, literal_left),
            if literal_left { literal } else { other },
            if literal_left { other } else { literal },
        ),
        fuel, original_cost, cancelled, deadline_expired,
    ) == meter_i32_result(
        i32_binary_value(
            op,
            if literal_left { literal } else { other },
            if literal_left { other } else { literal },
        ),
        fuel, original_cost, cancelled, deadline_expired,
    ),
{
    lemma_i32_literal_reduction_sound(op, literal, other, literal_left);
}

pub ghost enum I32NumericResult {
    Value(u32),
    Trap(TrapKind),
    Invalid,
}

pub open spec fn signed_i32(value: u32) -> int {
    if value < 0x8000_0000u32 { value as int } else { (value as int) - 4294967296 }
}

pub open spec fn trunc_quotient(left: int, right: int) -> Option<int> {
    if right == 0 {
        None
    } else {
        let a = if left < 0 { -left } else { left };
        let b = if right < 0 { -right } else { right };
        let q = a / b;
        Some(if (left < 0) != (right < 0) { -q } else { q })
    }
}

pub open spec fn i32_signed_div(left: u32, right: u32) -> I32NumericResult {
    if left == 0x8000_0000u32 && right == 0xffff_ffffu32 {
        I32NumericResult::Trap(TrapKind::IntegerOverflow)
    } else {
        match trunc_quotient(signed_i32(left), signed_i32(right)) {
            None => I32NumericResult::Trap(TrapKind::IntegerDivisionByZero),
            Some(q) => I32NumericResult::Value((q % 4294967296) as u32),
        }
    }
}

pub open spec fn i32_signed_rem(left: u32, right: u32) -> I32NumericResult {
    let a = signed_i32(left);
    let b = signed_i32(right);
    match trunc_quotient(a, b) {
        None => I32NumericResult::Trap(TrapKind::IntegerDivisionByZero),
        Some(q) => I32NumericResult::Value(((a - q * b) % 4294967296) as u32),
    }
}

pub open spec fn i32_unsigned_rem(left: u32, right: u32) -> I32NumericResult {
    if right == 0u32 {
        I32NumericResult::Trap(TrapKind::IntegerDivisionByZero)
    } else {
        I32NumericResult::Value(((left as int) % (right as int)) as u32)
    }
}

pub open spec fn i32_shl(left: u32, right: u32) -> u32 {
    left << (right & 31u32)
}
pub open spec fn i32_shr_u(left: u32, right: u32) -> u32 {
    left >> (right & 31u32)
}
pub open spec fn i32_shr_s(left: u32, right: u32) -> u32 {
    let n = right & 31u32;
    if n == 0u32 || left < 0x8000_0000u32 {
        left >> n
    } else {
        (left >> n) | (0xffff_ffffu32 << ((32 - n as int) as u32))
    }
}
pub open spec fn i32_rotr(left: u32, right: u32) -> u32 {
    let n = right & 31u32;
    if n == 0u32 {
        left
    } else {
        (left >> n) | (left << ((32 - n as int) as u32))
    }
}

pub open spec fn admitted_i32_numeric(op: Instr) -> bool {
    admitted_i32_binary(op) || match op {
        Instr::I32DivS | Instr::I32RemU | Instr::I32RemS | Instr::I32Or | Instr::I32Xor
        | Instr::I32Shl | Instr::I32ShrU | Instr::I32ShrS | Instr::I32Rotr => true,
        _ => false,
    }
}

// Total semantic classification, including distinct signed overflow and
// divide-by-zero results. The earlier Option API retains its old admitted
// subset; new proofs use this richer result rather than conflating traps.
pub open spec fn i32_numeric_result(op: Instr, left: u32, right: u32) -> I32NumericResult {
    if admitted_i32_binary(op) {
        match i32_binary_value(op, left, right) {
            Some(value) => I32NumericResult::Value(value),
            None => I32NumericResult::Trap(TrapKind::IntegerDivisionByZero),
        }
    } else {
        match op {
            Instr::I32DivS => i32_signed_div(left, right),
            Instr::I32RemS => i32_signed_rem(left, right),
            Instr::I32RemU => i32_unsigned_rem(left, right),
            Instr::I32Or => I32NumericResult::Value(left | right),
            Instr::I32Xor => I32NumericResult::Value(left ^ right),
            Instr::I32Shl => I32NumericResult::Value(i32_shl(left, right)),
            Instr::I32ShrU => I32NumericResult::Value(i32_shr_u(left, right)),
            Instr::I32ShrS => I32NumericResult::Value(i32_shr_s(left, right)),
            Instr::I32Rotr => I32NumericResult::Value(i32_rotr(left, right)),
            _ => I32NumericResult::Invalid,
        }
    }
}

pub open spec fn i32_numeric_transition(op: Instr, left: u32, right: u32, store: Store) -> Transition {
    if !admitted_i32_numeric(op) {
        Transition::Invalid
    } else {
        eval_steps(
            i32_binary_function(op),
            Frame {
                pc: 0,
                locals: seq![Value::I32(left), Value::I32(right)],
                stack: Seq::empty(),
                store,
            },
            4,
        )
    }
}

pub open spec fn wasm_i32_numeric(op: Instr, left: u32, right: u32) -> I32NumericResult {
    match i32_numeric_transition(op, left, right, Store { memories: Seq::empty(), globals: Seq::empty() }) {
        Transition::Return(values, _) => if values.len() == 1 {
            match values[0] {
                Value::I32(v) => I32NumericResult::Value(v),
                _ => I32NumericResult::Invalid,
            }
        } else { I32NumericResult::Invalid },
        Transition::Trap(kind, _) => I32NumericResult::Trap(kind),
        _ => I32NumericResult::Invalid,
    }
}

pub proof fn lemma_i32_numeric_transition(op: Instr, left: u32, right: u32, store: Store)
    requires admitted_i32_numeric(op),
    ensures match i32_numeric_result(op, left, right) {
        I32NumericResult::Value(value) => i32_numeric_transition(op, left, right, store)
            == Transition::Return(seq![Value::I32(value)], store),
        I32NumericResult::Trap(kind) => i32_numeric_transition(op, left, right, store)
            == Transition::Trap(kind, store),
        I32NumericResult::Invalid => i32_numeric_transition(op, left, right, store) == Transition::Invalid,
    },
{
    let f = i32_binary_function(op);
    let l = Value::I32(left);
    let r = Value::I32(right);
    let s0 = Frame { pc: 0, locals: seq![l, r], stack: Seq::empty(), store };
    let s1 = Frame { pc: 1, stack: seq![l], ..s0 };
    let s2 = Frame { pc: 2, stack: seq![l, r], ..s1 };
    assert(f.code.len() == 4);
    assert(s0.locals[0] == l && s0.locals[1] == r);
    assert(f.local_types[0] == ValueType::I32 && f.local_types[1] == ValueType::I32);
    assert(wasm_step(f, s0) == Transition::Next(s1));
    assert(s1.stack.push(r) =~= s2.stack);
    assert(wasm_step(f, s1) == Transition::Next(s2));
    assert(s2.stack[0] == l && s2.stack[1] == r);
    assert(s2.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    match i32_numeric_result(op, left, right) {
        I32NumericResult::Value(value) => {
            let result = seq![Value::I32(value)];
            let s3 = Frame { pc: 3, stack: result, ..s2 };
            assert(wasm_step(f, s2) == Transition::Next(s3));
            assert(typed_values(s3.stack, f.results));
            assert(wasm_step(f, s3) == Transition::Return(result, store));
            assert(eval_steps(f, s3, 1) == Transition::Return(result, store));
            assert(eval_steps(f, s2, 2) == eval_steps(f, s3, 1));
        },
        I32NumericResult::Trap(kind) => {
            assert(wasm_step(f, s2) == Transition::Trap(kind, store));
            assert(eval_steps(f, s2, 2) == Transition::Trap(kind, store));
        },
        I32NumericResult::Invalid => {
            assert(wasm_step(f, s2) == Transition::Invalid);
            assert(eval_steps(f, s2, 2) == Transition::Invalid);
        },
    }
    assert(eval_steps(f, s1, 3) == eval_steps(f, s2, 2));
    assert(eval_steps(f, s0, 4) == eval_steps(f, s1, 3));
}

pub proof fn lemma_wasm_i32_numeric(op: Instr, left: u32, right: u32)
    requires admitted_i32_numeric(op),
    ensures wasm_i32_numeric(op, left, right) == i32_numeric_result(op, left, right),
{
    lemma_i32_numeric_transition(op, left, right, Store { memories: Seq::empty(), globals: Seq::empty() });
}

pub proof fn lemma_i32_div_rem_traps(left: u32)
    ensures
        i32_signed_div(left, 0u32) == I32NumericResult::Trap(TrapKind::IntegerDivisionByZero),
        i32_signed_rem(left, 0u32) == I32NumericResult::Trap(TrapKind::IntegerDivisionByZero),
        i32_unsigned_rem(left, 0u32) == I32NumericResult::Trap(TrapKind::IntegerDivisionByZero),
        i32_signed_div(0x8000_0000u32, 0xffff_ffffu32)
            == I32NumericResult::Trap(TrapKind::IntegerOverflow),
        i32_signed_rem(0x8000_0000u32, 0xffff_ffffu32)
            == I32NumericResult::Value(0u32),
{
    assert(signed_i32(0x8000_0000u32) == -2147483648);
    assert(signed_i32(0xffff_ffffu32) == -1);
    assert(trunc_quotient(-2147483648, -1) == Some(2147483648));
}

pub proof fn lemma_i32_signed_examples()
    ensures
        i32_signed_div(0xffff_fff9u32, 3u32) == I32NumericResult::Value(0xffff_fffeu32),
        i32_signed_rem(0xffff_fff9u32, 3u32) == I32NumericResult::Value(0xffff_ffffu32),
        i32_signed_div(7u32, 0xffff_fffdu32) == I32NumericResult::Value(0xffff_fffeu32),
        i32_signed_rem(7u32, 0xffff_fffdu32) == I32NumericResult::Value(1u32),
{
    assert(signed_i32(0xffff_fff9u32) == -7);
    assert(signed_i32(0xffff_fffdu32) == -3);
    assert(trunc_quotient(-7, 3) == Some(-2));
    assert(trunc_quotient(7, -3) == Some(-2));
}

pub proof fn lemma_i32_shift_count_mask(left: u32, right: u32)
    ensures
        i32_shl(left, right) == i32_shl(left, right & 31u32),
        i32_shr_u(left, right) == i32_shr_u(left, right & 31u32),
        i32_shr_s(left, right) == i32_shr_s(left, right & 31u32),
        i32_rotl(left, right) == i32_rotl(left, right & 31u32),
        i32_rotr(left, right) == i32_rotr(left, right & 31u32),
{
    assert((right & 31u32) & 31u32 == right & 31u32) by (bit_vector);
}

pub proof fn lemma_i32_shift_examples()
    ensures
        i32_shr_u(0x8000_0000u32, 1u32) == 0x4000_0000u32,
        i32_shr_s(0x8000_0000u32, 1u32) == 0xc000_0000u32,
        i32_rotr(1u32, 1u32) == 0x8000_0000u32,
        i32_shl(1u32, 32u32) == 1u32,
{
    assert(1u32 & 31u32 == 1u32) by (bit_vector);
    assert(32u32 & 31u32 == 0u32) by (bit_vector);
    assert(0x8000_0000u32 >> 1u32 == 0x4000_0000u32) by (bit_vector);
    assert(0xffff_ffffu32 << 31u32 == 0x8000_0000u32) by (bit_vector);
    assert(0x4000_0000u32 | 0x8000_0000u32 == 0xc000_0000u32) by (bit_vector);
    assert(1u32 >> 1u32 == 0u32 && 1u32 << 31u32 == 0x8000_0000u32) by (bit_vector);
    assert(0u32 | 0x8000_0000u32 == 0x8000_0000u32) by (bit_vector);
    assert(1u32 << 0u32 == 1u32) by (bit_vector);
    assert(i32_rotr(1u32, 1u32) == (1u32 >> 1u32) | (1u32 << 31u32));
    assert(i32_shl(1u32, 32u32) == 1u32 << 0u32);
}


// i64 uses full 64-bit Wasm bit patterns, rather than narrowing the ABI
// slot to i32. Unsigned arithmetic modulo 2^64 remains mathematical.
pub open spec fn i64_add(left: u64, right: u64) -> u64 {
    (((left as int) + (right as int)) % 18446744073709551616) as u64
}
pub open spec fn i64_sub(left: u64, right: u64) -> u64 {
    (((left as int) - (right as int)) % 18446744073709551616) as u64
}
pub open spec fn i64_mul(left: u64, right: u64) -> u64 {
    (((left as int) * (right as int)) % 18446744073709551616) as u64
}
pub open spec fn i64_and(left: u64, right: u64) -> u64 {
    left & right
}
pub open spec fn i64_rotl(left: u64, right: u64) -> u64 {
    let shift = right & 63u64;
    if shift == 0u64 {
        left
    } else {
        (left << shift) | (left >> ((64 - shift as int) as u64))
    }
}
pub ghost enum I64NumericResult {
    Value(u64),
    Trap(TrapKind),
    Invalid,
}

pub open spec fn signed_i64(value: u64) -> int {
    if value < 0x8000_0000_0000_0000u64 { value as int } else { (value as int) - 18446744073709551616 }
}

pub open spec fn i64_signed_div(left: u64, right: u64) -> I64NumericResult {
    if left == 0x8000_0000_0000_0000u64 && right == 0xffff_ffff_ffff_ffffu64 {
        I64NumericResult::Trap(TrapKind::IntegerOverflow)
    } else {
        match trunc_quotient(signed_i64(left), signed_i64(right)) {
            None => I64NumericResult::Trap(TrapKind::IntegerDivisionByZero),
            Some(q) => I64NumericResult::Value((q % 18446744073709551616) as u64),
        }
    }
}

pub open spec fn i64_signed_rem(left: u64, right: u64) -> I64NumericResult {
    let a = signed_i64(left);
    let b = signed_i64(right);
    match trunc_quotient(a, b) {
        None => I64NumericResult::Trap(TrapKind::IntegerDivisionByZero),
        Some(q) => I64NumericResult::Value(((a - q * b) % 18446744073709551616) as u64),
    }
}

pub open spec fn i64_unsigned_rem(left: u64, right: u64) -> I64NumericResult {
    if right == 0u64 {
        I64NumericResult::Trap(TrapKind::IntegerDivisionByZero)
    } else {
        I64NumericResult::Value(((left as int) % (right as int)) as u64)
    }
}

pub open spec fn i64_shl(left: u64, right: u64) -> u64 {
    left << (right & 63u64)
}
pub open spec fn i64_shr_u(left: u64, right: u64) -> u64 {
    left >> (right & 63u64)
}
pub open spec fn i64_shr_s(left: u64, right: u64) -> u64 {
    let n = right & 63u64;
    if n == 0u64 || left < 0x8000_0000_0000_0000u64 {
        left >> n
    } else {
        (left >> n) | (0xffff_ffff_ffff_ffffu64 << ((64 - n as int) as u64))
    }
}
pub open spec fn i64_rotr(left: u64, right: u64) -> u64 {
    let n = right & 63u64;
    if n == 0u64 {
        left
    } else {
        (left >> n) | (left << ((64 - n as int) as u64))
    }
}

pub open spec fn admitted_i64_numeric(op: Instr) -> bool {
    match op {
        Instr::I64Add | Instr::I64Sub | Instr::I64Mul | Instr::I64DivU
        | Instr::I64DivS | Instr::I64RemU | Instr::I64RemS | Instr::I64And
        | Instr::I64Or | Instr::I64Xor | Instr::I64Shl | Instr::I64ShrU
        | Instr::I64ShrS | Instr::I64Rotl | Instr::I64Rotr => true,
        _ => false,
    }
}

pub open spec fn i64_numeric_result(op: Instr, left: u64, right: u64) -> I64NumericResult {
    match op {
        Instr::I64Add => I64NumericResult::Value(i64_add(left, right)),
        Instr::I64Sub => I64NumericResult::Value(i64_sub(left, right)),
        Instr::I64Mul => I64NumericResult::Value(i64_mul(left, right)),
        Instr::I64DivU => if right == 0u64 {
            I64NumericResult::Trap(TrapKind::IntegerDivisionByZero)
        } else {
            I64NumericResult::Value(((left as int) / (right as int)) as u64)
        },
        Instr::I64DivS => i64_signed_div(left, right),
        Instr::I64RemU => i64_unsigned_rem(left, right),
        Instr::I64RemS => i64_signed_rem(left, right),
        Instr::I64And => I64NumericResult::Value(i64_and(left, right)),
        Instr::I64Or => I64NumericResult::Value(left | right),
        Instr::I64Xor => I64NumericResult::Value(left ^ right),
        Instr::I64Shl => I64NumericResult::Value(i64_shl(left, right)),
        Instr::I64ShrU => I64NumericResult::Value(i64_shr_u(left, right)),
        Instr::I64ShrS => I64NumericResult::Value(i64_shr_s(left, right)),
        Instr::I64Rotl => I64NumericResult::Value(i64_rotl(left, right)),
        Instr::I64Rotr => I64NumericResult::Value(i64_rotr(left, right)),
        _ => I64NumericResult::Invalid,
    }
}

pub open spec fn i64_binary_function(op: Instr) -> Function {
    Function {
        local_types: seq![ValueType::I64, ValueType::I64],
        results: seq![ValueType::I64],
        code: seq![Instr::LocalGet(0), Instr::LocalGet(1), op, Instr::End],
    }
}

pub open spec fn i64_numeric_transition(op: Instr, left: u64, right: u64, store: Store) -> Transition {
    if !admitted_i64_numeric(op) {
        Transition::Invalid
    } else {
        eval_steps(
            i64_binary_function(op),
            Frame {
                pc: 0,
                locals: seq![Value::I64(left), Value::I64(right)],
                stack: Seq::empty(),
                store,
            },
            4,
        )
    }
}

pub open spec fn wasm_i64_numeric(op: Instr, left: u64, right: u64) -> I64NumericResult {
    match i64_numeric_transition(op, left, right, Store { memories: Seq::empty(), globals: Seq::empty() }) {
        Transition::Return(values, _) => if values.len() == 1 {
            match values[0] {
                Value::I64(v) => I64NumericResult::Value(v),
                _ => I64NumericResult::Invalid,
            }
        } else { I64NumericResult::Invalid },
        Transition::Trap(kind, _) => I64NumericResult::Trap(kind),
        _ => I64NumericResult::Invalid,
    }
}

pub proof fn lemma_i64_numeric_transition(op: Instr, left: u64, right: u64, store: Store)
    requires admitted_i64_numeric(op),
    ensures match i64_numeric_result(op, left, right) {
        I64NumericResult::Value(value) => i64_numeric_transition(op, left, right, store)
            == Transition::Return(seq![Value::I64(value)], store),
        I64NumericResult::Trap(kind) => i64_numeric_transition(op, left, right, store)
            == Transition::Trap(kind, store),
        I64NumericResult::Invalid => i64_numeric_transition(op, left, right, store) == Transition::Invalid,
    },
{
    let f = i64_binary_function(op);
    let l = Value::I64(left);
    let r = Value::I64(right);
    let s0 = Frame { pc: 0, locals: seq![l, r], stack: Seq::empty(), store };
    let s1 = Frame { pc: 1, stack: seq![l], ..s0 };
    let s2 = Frame { pc: 2, stack: seq![l, r], ..s1 };
    assert(f.code.len() == 4);
    assert(s0.locals[0] == l && s0.locals[1] == r);
    assert(f.local_types[0] == ValueType::I64 && f.local_types[1] == ValueType::I64);
    assert(wasm_step(f, s0) == Transition::Next(s1));
    assert(s1.stack.push(r) =~= s2.stack);
    assert(wasm_step(f, s1) == Transition::Next(s2));
    assert(s2.stack[0] == l && s2.stack[1] == r);
    assert(s2.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    match i64_numeric_result(op, left, right) {
        I64NumericResult::Value(value) => {
            let result = seq![Value::I64(value)];
            let s3 = Frame { pc: 3, stack: result, ..s2 };
            assert(wasm_step(f, s2) == Transition::Next(s3));
            assert(typed_values(s3.stack, f.results));
            assert(wasm_step(f, s3) == Transition::Return(result, store));
            assert(eval_steps(f, s3, 1) == Transition::Return(result, store));
            assert(eval_steps(f, s2, 2) == eval_steps(f, s3, 1));
        },
        I64NumericResult::Trap(kind) => {
            assert(wasm_step(f, s2) == Transition::Trap(kind, store));
            assert(eval_steps(f, s2, 2) == Transition::Trap(kind, store));
        },
        I64NumericResult::Invalid => {
            assert(wasm_step(f, s2) == Transition::Invalid);
            assert(eval_steps(f, s2, 2) == Transition::Invalid);
        },
    }
    assert(eval_steps(f, s1, 3) == eval_steps(f, s2, 2));
    assert(eval_steps(f, s0, 4) == eval_steps(f, s1, 3));
}

pub proof fn lemma_wasm_i64_numeric(op: Instr, left: u64, right: u64)
    requires admitted_i64_numeric(op),
    ensures wasm_i64_numeric(op, left, right) == i64_numeric_result(op, left, right),
{
    lemma_i64_numeric_transition(op, left, right, Store { memories: Seq::empty(), globals: Seq::empty() });
}

pub proof fn lemma_i64_div_rem_traps(left: u64)
    ensures
        i64_signed_div(left, 0u64) == I64NumericResult::Trap(TrapKind::IntegerDivisionByZero),
        i64_signed_rem(left, 0u64) == I64NumericResult::Trap(TrapKind::IntegerDivisionByZero),
        i64_unsigned_rem(left, 0u64) == I64NumericResult::Trap(TrapKind::IntegerDivisionByZero),
        i64_signed_div(0x8000_0000_0000_0000u64, 0xffff_ffff_ffff_ffffu64)
            == I64NumericResult::Trap(TrapKind::IntegerOverflow),
        i64_signed_rem(0x8000_0000_0000_0000u64, 0xffff_ffff_ffff_ffffu64)
            == I64NumericResult::Value(0u64),
{
    assert(signed_i64(0x8000_0000_0000_0000u64) == -9223372036854775808);
    assert(signed_i64(0xffff_ffff_ffff_ffffu64) == -1);
    assert(trunc_quotient(-9223372036854775808, -1) == Some(9223372036854775808));
}

pub proof fn lemma_i64_signed_examples()
    ensures
        i64_signed_div(0xffff_ffff_ffff_fff9u64, 3u64) == I64NumericResult::Value(0xffff_ffff_ffff_fffeu64),
        i64_signed_rem(0xffff_ffff_ffff_fff9u64, 3u64) == I64NumericResult::Value(0xffff_ffff_ffff_ffffu64),
        i64_signed_div(7u64, 0xffff_ffff_ffff_fffdu64) == I64NumericResult::Value(0xffff_ffff_ffff_fffeu64),
        i64_signed_rem(7u64, 0xffff_ffff_ffff_fffdu64) == I64NumericResult::Value(1u64),
{
    assert(signed_i64(0xffff_ffff_ffff_fff9u64) == -7);
    assert(signed_i64(0xffff_ffff_ffff_fffdu64) == -3);
    assert(trunc_quotient(-7, 3) == Some(-2));
    assert(trunc_quotient(7, -3) == Some(-2));
}

pub proof fn lemma_i64_shift_count_mask(left: u64, right: u64)
    ensures
        i64_shl(left, right) == i64_shl(left, right & 63u64),
        i64_shr_u(left, right) == i64_shr_u(left, right & 63u64),
        i64_shr_s(left, right) == i64_shr_s(left, right & 63u64),
        i64_rotl(left, right) == i64_rotl(left, right & 63u64),
        i64_rotr(left, right) == i64_rotr(left, right & 63u64),
{
    assert((right & 63u64) & 63u64 == right & 63u64) by (bit_vector);
}

pub proof fn lemma_i64_shift_examples()
    ensures
        i64_shr_u(0x8000_0000_0000_0000u64, 1u64) == 0x4000_0000_0000_0000u64,
        i64_shr_s(0x8000_0000_0000_0000u64, 1u64) == 0xc000_0000_0000_0000u64,
        i64_rotr(1u64, 1u64) == 0x8000_0000_0000_0000u64,
        i64_shl(1u64, 64u64) == 1u64,
{
    assert(1u64 & 63u64 == 1u64) by (bit_vector);
    assert(64u64 & 63u64 == 0u64) by (bit_vector);
    assert(0x8000_0000_0000_0000u64 >> 1u64 == 0x4000_0000_0000_0000u64) by (bit_vector);
    assert(0xffff_ffff_ffff_ffffu64 << 63u64 == 0x8000_0000_0000_0000u64) by (bit_vector);
    assert(0x4000_0000_0000_0000u64 | 0x8000_0000_0000_0000u64 == 0xc000_0000_0000_0000u64) by (bit_vector);
    assert(1u64 >> 1u64 == 0u64 && 1u64 << 63u64 == 0x8000_0000_0000_0000u64) by (bit_vector);
    assert(0u64 | 0x8000_0000_0000_0000u64 == 0x8000_0000_0000_0000u64) by (bit_vector);
    assert(1u64 << 0u64 == 1u64) by (bit_vector);
    assert(i64_rotr(1u64, 1u64) == (1u64 >> 1u64) | (1u64 << 63u64));
    assert(i64_shl(1u64, 64u64) == 1u64 << 0u64);
}

pub proof fn lemma_i64_wraps_and_div_zero()
    ensures
        i64_add(0xffff_ffff_ffff_ffffu64, 1u64) == 0u64,
        i64_sub(0u64, 1u64) == 0xffff_ffff_ffff_ffffu64,
        i64_mul(0x8000_0000_0000_0000u64, 2u64) == 0u64,
        i64_numeric_result(Instr::I64DivU, 1u64, 0u64)
            == I64NumericResult::Trap(TrapKind::IntegerDivisionByZero),
{
}

pub proof fn lemma_i64_div_u_zero(left: u64, store: Store)
    ensures i64_numeric_transition(Instr::I64DivU, left, 0u64, store)
        == Transition::Trap(TrapKind::IntegerDivisionByZero, store),
{
    lemma_i64_numeric_transition(Instr::I64DivU, left, 0u64, store);
}

// Comparisons return i32 (zero or one), including comparisons of i64.
// Signed ordering is mathematical two's-complement interpretation,
// independent of the host's choice of signed/unsigned instructions.
pub open spec fn bool_i32(condition: bool) -> u32 {
    if condition { 1u32 } else { 0u32 }
}

pub open spec fn i32_compare(op: Instr, left: u32, right: u32) -> Option<u32> {
    match op {
        Instr::I32Eq => Some(bool_i32(left == right)),
        Instr::I32Ne => Some(bool_i32(left != right)),
        Instr::I32LtS => Some(bool_i32(signed_i32(left) < signed_i32(right))),
        Instr::I32LtU => Some(bool_i32(left < right)),
        Instr::I32GtS => Some(bool_i32(signed_i32(left) > signed_i32(right))),
        Instr::I32GtU => Some(bool_i32(left > right)),
        Instr::I32LeS => Some(bool_i32(signed_i32(left) <= signed_i32(right))),
        Instr::I32LeU => Some(bool_i32(left <= right)),
        Instr::I32GeS => Some(bool_i32(signed_i32(left) >= signed_i32(right))),
        Instr::I32GeU => Some(bool_i32(left >= right)),
        _ => None,
    }
}

pub open spec fn i64_compare(op: Instr, left: u64, right: u64) -> Option<u32> {
    match op {
        Instr::I64Eq => Some(bool_i32(left == right)),
        Instr::I64Ne => Some(bool_i32(left != right)),
        Instr::I64LtS => Some(bool_i32(signed_i64(left) < signed_i64(right))),
        Instr::I64LtU => Some(bool_i32(left < right)),
        Instr::I64GtS => Some(bool_i32(signed_i64(left) > signed_i64(right))),
        Instr::I64GtU => Some(bool_i32(left > right)),
        Instr::I64LeS => Some(bool_i32(signed_i64(left) <= signed_i64(right))),
        Instr::I64LeU => Some(bool_i32(left <= right)),
        Instr::I64GeS => Some(bool_i32(signed_i64(left) >= signed_i64(right))),
        Instr::I64GeU => Some(bool_i32(left >= right)),
        _ => None,
    }
}

pub open spec fn admitted_integer_compare(op: Instr) -> bool {
    match op {
        Instr::I32Eq | Instr::I32Ne | Instr::I32LtS | Instr::I32LtU | Instr::I32GtS
            | Instr::I32GtU | Instr::I32LeS | Instr::I32LeU | Instr::I32GeS | Instr::I32GeU
            | Instr::I64Eq | Instr::I64Ne | Instr::I64LtS | Instr::I64LtU | Instr::I64GtS
            | Instr::I64GtU | Instr::I64LeS | Instr::I64LeU | Instr::I64GeS | Instr::I64GeU => true,
        _ => false,
    }
}

pub open spec fn integer_compare_result(op: Instr, left: Value, right: Value) -> Option<u32> {
    match (left, right) {
        (Value::I32(a), Value::I32(b)) => i32_compare(op, a, b),
        (Value::I64(a), Value::I64(b)) => i64_compare(op, a, b),
        _ => None,
    }
}

pub open spec fn integer_compare(frame: Frame, op: Instr) -> Transition {
    let len = frame.stack.len();
    if len < 2 {
        Transition::Invalid
    } else {
        match integer_compare_result(op, frame.stack[(len - 2) as int], frame.stack[(len - 1) as int]) {
            Some(result) => advance(frame, frame.stack.subrange(0, (len - 2) as int).push(Value::I32(result))),
            None => Transition::Invalid,
        }
    }
}

pub open spec fn integer_compare_function(op: Instr, ty: ValueType) -> Function {
    Function {
        code: seq![Instr::LocalGet(0), Instr::LocalGet(1), op, Instr::End],
        local_types: seq![ty, ty],
        results: seq![ValueType::I32],
    }
}

pub open spec fn integer_compare_transition(op: Instr, left: Value, right: Value, store: Store) -> Transition {
    if !admitted_integer_compare(op) || value_type(left) != value_type(right) {
        Transition::Invalid
    } else {
        eval_steps(
            integer_compare_function(op, value_type(left)),
            Frame { pc: 0, locals: seq![left, right], stack: Seq::empty(), store },
            4,
        )
    }
}

pub open spec fn wasm_integer_compare(op: Instr, left: Value, right: Value) -> Option<u32> {
    match integer_compare_transition(op, left, right, Store { memories: Seq::empty(), globals: Seq::empty() }) {
        Transition::Return(values, _) => if values.len() == 1 {
            match values[0] {
                Value::I32(value) => Some(value),
                _ => None,
            }
        } else { None },
        _ => None,
    }
}

pub proof fn lemma_integer_compare_transition(op: Instr, left: Value, right: Value, store: Store)
    requires admitted_integer_compare(op), value_type(left) == value_type(right),
    ensures match integer_compare_result(op, left, right) {
        Some(value) => integer_compare_transition(op, left, right, store)
            == Transition::Return(seq![Value::I32(value)], store),
        None => integer_compare_transition(op, left, right, store) == Transition::Invalid,
    },
{
    let f = integer_compare_function(op, value_type(left));
    let s0 = Frame { pc: 0, locals: seq![left, right], stack: Seq::empty(), store };
    let s1 = Frame { pc: 1, stack: seq![left], ..s0 };
    let s2 = Frame { pc: 2, stack: seq![left, right], ..s1 };
    assert(f.code.len() == 4);
    assert(s0.locals[0] == left && s0.locals[1] == right);
    assert(f.local_types[0] == value_type(left) && f.local_types[1] == value_type(right));
    assert(wasm_step(f, s0) == Transition::Next(s1));
    assert(s1.stack.push(right) =~= s2.stack);
    assert(wasm_step(f, s1) == Transition::Next(s2));
    assert(s2.stack[0] == left && s2.stack[1] == right);
    assert(s2.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    match integer_compare_result(op, left, right) {
        Some(value) => {
            let result = seq![Value::I32(value)];
            let s3 = Frame { pc: 3, stack: result, ..s2 };
            assert(wasm_step(f, s2) == Transition::Next(s3));
            assert(typed_values(s3.stack, f.results));
            assert(wasm_step(f, s3) == Transition::Return(result, store));
            assert(eval_steps(f, s3, 1) == Transition::Return(result, store));
            assert(eval_steps(f, s2, 2) == eval_steps(f, s3, 1));
        },
        None => {
            assert(wasm_step(f, s2) == Transition::Invalid);
            assert(eval_steps(f, s2, 2) == Transition::Invalid);
        },
    }
    assert(eval_steps(f, s1, 3) == eval_steps(f, s2, 2));
    assert(eval_steps(f, s0, 4) == eval_steps(f, s1, 3));
}

pub proof fn lemma_wasm_integer_compare(op: Instr, left: Value, right: Value)
    requires admitted_integer_compare(op), value_type(left) == value_type(right),
    ensures wasm_integer_compare(op, left, right) == integer_compare_result(op, left, right),
{
    lemma_integer_compare_transition(op, left, right, Store { memories: Seq::empty(), globals: Seq::empty() });
}

pub proof fn lemma_integer_compare_is_boolean(op: Instr, left: Value, right: Value)
    ensures match integer_compare_result(op, left, right) {
        Some(value) => value == 0u32 || value == 1u32,
        None => true,
    },
{
    match (left, right) {
        (Value::I32(a), Value::I32(b)) => {},
        (Value::I64(a), Value::I64(b)) => {},
        _ => {},
    }
}

pub proof fn lemma_integer_compare_signed_unsigned_examples()
    ensures
        i32_compare(Instr::I32LtS, 0xffff_ffffu32, 0u32) == Some(1u32),
        i32_compare(Instr::I32LtU, 0xffff_ffffu32, 0u32) == Some(0u32),
        i64_compare(Instr::I64LtS, 0xffff_ffff_ffff_ffffu64, 0u64) == Some(1u32),
        i64_compare(Instr::I64LtU, 0xffff_ffff_ffff_ffffu64, 0u64) == Some(0u32),
        i64_compare(Instr::I64Eq, 0x0000_0001_0000_0000u64, 0u64) == Some(0u32),
{
    assert(signed_i32(0xffff_ffffu32) == -1);
    assert(signed_i64(0xffff_ffff_ffff_ffffu64) == -1);
}

// signed_low first truncates to the selected source width, then
// interprets the low bits as a signed value. All callers use positive
// power-of-two moduli. Conversion to a target bit pattern uses modulo
// the target width, not implementation-defined host casts.
pub open spec fn signed_low(value: int, modulus: int) -> int {
    let low = value % modulus;
    if low >= modulus / 2 { low - modulus } else { low }
}

pub open spec fn integer_unary_result(op: Instr, input: Value) -> Option<Value> {
    match (op, input) {
        (Instr::I32Clz, Value::I32(value)) => Some(Value::I32(count_leading_zero(value as u64, 32) as u32)),
        (Instr::I32Ctz, Value::I32(value)) => Some(Value::I32(count_trailing_zero(value as u64, 32) as u32)),
        (Instr::I32Popcnt, Value::I32(value)) => Some(Value::I32(count_set_bits(value as u64, 32) as u32)),
        (Instr::I64Clz, Value::I64(value)) => Some(Value::I64(count_leading_zero(value, 64) as u64)),
        (Instr::I64Ctz, Value::I64(value)) => Some(Value::I64(count_trailing_zero(value, 64) as u64)),
        (Instr::I64Popcnt, Value::I64(value)) => Some(Value::I64(count_set_bits(value, 64) as u64)),
        (Instr::I32Eqz, Value::I32(value)) => Some(Value::I32(bool_i32(value == 0u32))),
        (Instr::I64Eqz, Value::I64(value)) => Some(Value::I32(bool_i32(value == 0u64))),
        (Instr::I32WrapI64, Value::I64(value)) => Some(Value::I32(raw_slot_i32(value))),
        (Instr::I64ExtendI32S, Value::I32(value)) =>
            Some(Value::I64((signed_i32(value) % 18446744073709551616) as u64)),
        (Instr::I64ExtendI32U, Value::I32(value)) => Some(Value::I64(value as u64)),
        (Instr::I32Extend8S, Value::I32(value)) =>
            Some(Value::I32((signed_low(value as int, 256) % 4294967296) as u32)),
        (Instr::I32Extend16S, Value::I32(value)) =>
            Some(Value::I32((signed_low(value as int, 65536) % 4294967296) as u32)),
        (Instr::I64Extend8S, Value::I64(value)) =>
            Some(Value::I64((signed_low(value as int, 256) % 18446744073709551616) as u64)),
        (Instr::I64Extend16S, Value::I64(value)) =>
            Some(Value::I64((signed_low(value as int, 65536) % 18446744073709551616) as u64)),
        (Instr::I64Extend32S, Value::I64(value)) =>
            Some(Value::I64((signed_low(value as int, 4294967296) % 18446744073709551616) as u64)),
        _ => None,
    }
}

pub open spec fn integer_unary_result_type(op: Instr) -> Option<ValueType> {
    match op {
        Instr::I32Eqz | Instr::I64Eqz | Instr::I32WrapI64
        | Instr::I32Extend8S | Instr::I32Extend16S
        | Instr::I32Clz | Instr::I32Ctz | Instr::I32Popcnt => Some(ValueType::I32),
        Instr::I64ExtendI32S | Instr::I64ExtendI32U | Instr::I64Extend8S
        | Instr::I64Extend16S | Instr::I64Extend32S
        | Instr::I64Clz | Instr::I64Ctz | Instr::I64Popcnt => Some(ValueType::I64),
        _ => None,
    }
}

pub open spec fn integer_unary(frame: Frame, op: Instr) -> Transition {
    if frame.stack.len() == 0 {
        Transition::Invalid
    } else {
        let top = (frame.stack.len() - 1) as int;
        match integer_unary_result(op, frame.stack[top]) {
            Some(value) => advance(frame, frame.stack.subrange(0, top).push(value)),
            None => Transition::Invalid,
        }
    }
}

pub open spec fn integer_unary_transition(op: Instr, input: Value, store: Store) -> Transition {
    match integer_unary_result_type(op) {
        None => Transition::Invalid,
        Some(ty) => eval_steps(
            Function { code: seq![Instr::LocalGet(0), op, Instr::End],
                local_types: seq![value_type(input)], results: seq![ty] },
            Frame { pc: 0, locals: seq![input], stack: Seq::empty(), store },
            3,
        ),
    }
}

pub open spec fn wasm_integer_unary(op: Instr, input: Value) -> Option<Value> {
    match integer_unary_transition(op, input, Store { memories: Seq::empty(), globals: Seq::empty() }) {
        Transition::Return(values, _) => if values.len() == 1 { Some(values[0]) } else { None },
        _ => None,
    }
}

pub proof fn lemma_integer_unary_transition(op: Instr, input: Value, store: Store)
    ensures match integer_unary_result(op, input) {
        Some(value) => integer_unary_transition(op, input, store)
            == Transition::Return(seq![value], store),
        None => integer_unary_transition(op, input, store) == Transition::Invalid,
    },
{
    match integer_unary_result_type(op) {
        None => assert(integer_unary_result(op, input) == None::<Value>),
        Some(ty) => {
            let f = Function { code: seq![Instr::LocalGet(0), op, Instr::End],
                local_types: seq![value_type(input)], results: seq![ty] };
            let s0 = Frame { pc: 0, locals: seq![input], stack: Seq::empty(), store };
            let s1 = Frame { pc: 1, stack: seq![input], ..s0 };
            assert(s0.locals[0] == input && f.local_types[0] == value_type(input));
            assert(wasm_step(f, s0) == Transition::Next(s1));
            assert(s1.stack[0] == input);
            assert(s1.stack.subrange(0, 0) =~= Seq::<Value>::empty());
            match integer_unary_result(op, input) {
                Some(value) => {
                    let result = seq![value];
                    let s2 = Frame { pc: 2, stack: result, ..s1 };
                    assert(value_type(value) == ty);
                    assert(wasm_step(f, s1) == Transition::Next(s2));
                    assert(typed_values(result, f.results));
                    assert(wasm_step(f, s2) == Transition::Return(result, store));
                    assert(eval_steps(f, s2, 1) == Transition::Return(result, store));
                    assert(eval_steps(f, s1, 2) == eval_steps(f, s2, 1));
                },
                None => {
                    assert(wasm_step(f, s1) == Transition::Invalid);
                    assert(eval_steps(f, s1, 2) == Transition::Invalid);
                },
            }
            assert(eval_steps(f, s0, 3) == eval_steps(f, s1, 2));
        },
    }
}

pub proof fn lemma_wasm_integer_unary(op: Instr, input: Value)
    ensures wasm_integer_unary(op, input) == integer_unary_result(op, input),
{
    lemma_integer_unary_transition(op, input, Store { memories: Seq::empty(), globals: Seq::empty() });
}

pub proof fn lemma_integer_width_examples()
    ensures
        integer_unary_result(Instr::I64Eqz, Value::I64(0x0000_0001_0000_0000u64)) == Some(Value::I32(0u32)),
        integer_unary_result(Instr::I32WrapI64, Value::I64(0xffff_ffff_1234_5678u64)) == Some(Value::I32(0x1234_5678u32)),
        integer_unary_result(Instr::I64ExtendI32S, Value::I32(0x8000_0000u32)) == Some(Value::I64(0xffff_ffff_8000_0000u64)),
        integer_unary_result(Instr::I64ExtendI32U, Value::I32(0x8000_0000u32)) == Some(Value::I64(0x0000_0000_8000_0000u64)),
        integer_unary_result(Instr::I32Extend8S, Value::I32(0x0123_4580u32)) == Some(Value::I32(0xffff_ff80u32)),
        integer_unary_result(Instr::I32Extend16S, Value::I32(0xabcd_8000u32)) == Some(Value::I32(0xffff_8000u32)),
        integer_unary_result(Instr::I64Extend8S, Value::I64(0x1234_5678_abcd_ef80u64)) == Some(Value::I64(0xffff_ffff_ffff_ff80u64)),
        integer_unary_result(Instr::I64Extend16S, Value::I64(0x1234_5678_abcd_8000u64)) == Some(Value::I64(0xffff_ffff_ffff_8000u64)),
        integer_unary_result(Instr::I64Extend32S, Value::I64(0x1234_5678_8000_0000u64)) == Some(Value::I64(0xffff_ffff_8000_0000u64)),
{
}

pub proof fn lemma_integer_unsigned_extend_then_wrap(value: u32)
    ensures
        integer_unary_result(Instr::I64ExtendI32U, Value::I32(value)) == Some(Value::I64(value as u64)),
        integer_unary_result(Instr::I32WrapI64, Value::I64(value as u64)) == Some(Value::I32(value)),
{
    assert(0 <= value as int && (value as int) < 4294967296);
}

// Exact source fixture for (memory 1) and an exported function
// (param i32 i32) (result i32):
// local.get 0; local.get 1; i32.store; local.get 0; i32.load; end.
// Alignment hints are omitted after validation; offsets are zero, and
// both memargs resolve to memory identity zero. The source proof ranges
// over valid memory32 byte sequences, not host pointers or allocation.
pub open spec fn memory_roundtrip_arg() -> MemArg {
    MemArg { memory: 0, offset: 0, address_type: ValueType::I32 }
}

pub open spec fn memory_roundtrip_function() -> Function {
    Function {
        local_types: seq![ValueType::I32, ValueType::I32],
        results: seq![ValueType::I32],
        code: seq![
            Instr::LocalGet(0), Instr::LocalGet(1), Instr::I32Store(memory_roundtrip_arg()),
            Instr::LocalGet(0), Instr::I32Load(memory_roundtrip_arg()), Instr::End,
        ],
    }
}

pub open spec fn wasm_memory_roundtrip(address: u32, value: u32, store: Store) -> Transition {
    eval_steps(
        memory_roundtrip_function(),
        Frame { pc: 0, locals: seq![Value::I32(address), Value::I32(value)],
            stack: Seq::empty(), store },
        6,
    )
}

pub open spec fn memory_roundtrip_expected(address: u32, value: u32, store: Store) -> Transition {
    if store.memories.len() == 0 || !valid_memory_arg(store.memories[0], memory_roundtrip_arg()) {
        Transition::Invalid
    } else {
        match store_le_i32(store.memories[0], address as nat, value) {
            None => Transition::Trap(TrapKind::MemoryOutOfBounds, store),
            Some(written) => Transition::Return(seq![Value::I32(value)], Store {
                memories: store.memories.update(0, written), ..store
            }),
        }
    }
}

pub proof fn lemma_wasm_memory_roundtrip(address: u32, value: u32, store: Store)
    ensures wasm_memory_roundtrip(address, value, store) == memory_roundtrip_expected(address, value, store),
{
    let f = memory_roundtrip_function();
    let arg = memory_roundtrip_arg();
    let a = Value::I32(address);
    let v = Value::I32(value);
    let s0 = Frame { pc: 0, locals: seq![a, v], stack: Seq::empty(), store };
    let s1 = Frame { pc: 1, stack: seq![a], ..s0 };
    let s2 = Frame { pc: 2, stack: seq![a, v], ..s1 };
    assert(s0.locals[0] == a && s0.locals[1] == v);
    assert(wasm_step(f, s0) == Transition::Next(s1));
    assert(s1.stack.push(v) =~= s2.stack);
    assert(wasm_step(f, s1) == Transition::Next(s2));
    assert(s2.stack[0] == a && s2.stack[1] == v);
    assert(s2.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    if store.memories.len() == 0 || !valid_memory_arg(store.memories[0], arg) {
        assert(wasm_step(f, s2) == Transition::Invalid);
        assert(eval_steps(f, s2, 4) == Transition::Invalid);
    } else if (address as nat) + 4 > store.memories[0].len() {
        lemma_store_oob(s2, arg, address as nat, value);
        assert(wasm_step(f, s2) == Transition::Trap(TrapKind::MemoryOutOfBounds, store));
        assert(eval_steps(f, s2, 4) == Transition::Trap(TrapKind::MemoryOutOfBounds, store));
    } else {
        let bytes = store.memories[0];
        lemma_little_endian_roundtrip(bytes, address as nat, value);
        let written = store_le_i32(bytes, address as nat, value).unwrap();
        let updated = Store { memories: store.memories.update(0, written), ..store };
        let s3 = Frame { pc: 3, stack: Seq::empty(), store: updated, ..s2 };
        let s4 = Frame { pc: 4, stack: seq![a], ..s3 };
        let s5 = Frame { pc: 5, stack: seq![v], ..s4 };
        assert(wasm_step(f, s2) == Transition::Next(s3));
        assert(s3.stack.push(a) =~= s4.stack);
        assert(wasm_step(f, s3) == Transition::Next(s4));
        assert(updated.memories[0] == written);
        assert(written.len() == bytes.len());
        assert(load_le_i32(written, address as nat) == Some(value));
        assert(s4.stack.subrange(0, 0).push(v) =~= s5.stack);
        assert(wasm_step(f, s4) == Transition::Next(s5));
        assert(typed_values(s5.stack, f.results));
        assert(wasm_step(f, s5) == Transition::Return(seq![v], updated));
        assert(eval_steps(f, s5, 1) == Transition::Return(seq![v], updated));
        assert(eval_steps(f, s4, 2) == eval_steps(f, s5, 1));
        assert(eval_steps(f, s3, 3) == eval_steps(f, s4, 2));
        assert(eval_steps(f, s2, 4) == eval_steps(f, s3, 3));
    }
    assert(eval_steps(f, s1, 5) == eval_steps(f, s2, 4));
    assert(eval_steps(f, s0, 6) == eval_steps(f, s1, 5));
}

pub proof fn lemma_memory_roundtrip_oob(address: u32, value: u32, store: Store)
    requires store.memories.len() > 0,
        valid_memory_arg(store.memories[0], memory_roundtrip_arg()),
        (address as nat) + 4 > store.memories[0].len(),
    ensures wasm_memory_roundtrip(address, value, store)
        == Transition::Trap(TrapKind::MemoryOutOfBounds, store),
{
    lemma_wasm_memory_roundtrip(address, value, store);
}

pub proof fn lemma_memory_roundtrip_preserves_unrelated_state(address: u32, value: u32, store: Store)
    requires store.memories.len() > 0,
        valid_memory_arg(store.memories[0], memory_roundtrip_arg()),
        (address as nat) + 4 <= store.memories[0].len(),
    ensures match wasm_memory_roundtrip(address, value, store) {
        Transition::Return(results, updated) =>
            results == seq![Value::I32(value)] && updated.globals == store.globals
            && updated.memories.len() == store.memories.len()
            && updated.memories[0].len() == store.memories[0].len()
            && load_le_i32(updated.memories[0], address as nat) == Some(value)
            && (forall |i: int| 0 < i < store.memories.len()
                ==> #[trigger] updated.memories[i] == store.memories[i])
            && (forall |i: int| 0 <= i < store.memories[0].len()
                && (i < (address as int) || i >= (address as int) + 4)
                ==> #[trigger] updated.memories[0][i] == store.memories[0][i]),
        _ => false,
    },
{
    lemma_wasm_memory_roundtrip(address, value, store);
    lemma_little_endian_roundtrip(store.memories[0], address as nat, value);
    let written = store_le_i32(store.memories[0], address as nat, value).unwrap();
    let memories = store.memories.update(0, written);
    assert(memories[0] == written);
    assert forall |i: int| 0 < i < store.memories.len()
        implies memories[i] == store.memories[i] by {
        assert(i != 0);
    }
}

// Exact source fixture for mutable i32 global identity zero:
// local.get 0; global.set 0; global.get 0; end.
// The proof allows arbitrary prior values; valid fixture initialization
// to 3 is one instance. The linking step still must prove identity zero.
pub open spec fn global_roundtrip_function() -> Function {
    Function {
        local_types: seq![ValueType::I32],
        results: seq![ValueType::I32],
        code: seq![Instr::LocalGet(0), Instr::GlobalSet(0), Instr::GlobalGet(0), Instr::End],
    }
}

pub open spec fn wasm_global_roundtrip(value: u32, store: Store) -> Transition {
    eval_steps(
        global_roundtrip_function(),
        Frame { pc: 0, locals: seq![Value::I32(value)], stack: Seq::empty(), store },
        4,
    )
}

pub open spec fn global_roundtrip_expected(value: u32, store: Store) -> Transition {
    if store.globals.len() == 0 || !store.globals[0].mutable
        || value_type(store.globals[0].value) != ValueType::I32
    {
        Transition::Invalid
    } else {
        Transition::Return(seq![Value::I32(value)], Store {
            globals: store.globals.update(0, Global { value: Value::I32(value), ..store.globals[0] }),
            ..store
        })
    }
}

pub proof fn lemma_wasm_global_roundtrip(value: u32, store: Store)
    ensures wasm_global_roundtrip(value, store) == global_roundtrip_expected(value, store),
{
    let f = global_roundtrip_function();
    let v = Value::I32(value);
    let s0 = Frame { pc: 0, locals: seq![v], stack: Seq::empty(), store };
    let s1 = Frame { pc: 1, stack: seq![v], ..s0 };
    assert(s0.locals[0] == v);
    assert(wasm_step(f, s0) == Transition::Next(s1));
    assert(s1.stack[0] == v);
    assert(s1.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    if store.globals.len() == 0 || !store.globals[0].mutable
        || value_type(store.globals[0].value) != ValueType::I32
    {
        assert(wasm_step(f, s1) == Transition::Invalid);
        assert(eval_steps(f, s1, 3) == Transition::Invalid);
    } else {
        let updated = Store {
            globals: store.globals.update(0, Global { value: v, ..store.globals[0] }), ..store
        };
        let s2 = Frame { pc: 2, stack: Seq::empty(), store: updated, ..s1 };
        let s3 = Frame { pc: 3, stack: seq![v], ..s2 };
        assert(wasm_step(f, s1) == Transition::Next(s2));
        assert(updated.globals[0].value == v);
        assert(wasm_step(f, s2) == Transition::Next(s3));
        assert(typed_values(s3.stack, f.results));
        assert(wasm_step(f, s3) == Transition::Return(seq![v], updated));
        assert(eval_steps(f, s3, 1) == Transition::Return(seq![v], updated));
        assert(eval_steps(f, s2, 2) == eval_steps(f, s3, 1));
        assert(eval_steps(f, s1, 3) == eval_steps(f, s2, 2));
    }
    assert(eval_steps(f, s0, 4) == eval_steps(f, s1, 3));
}

pub proof fn lemma_global_roundtrip_preserves_unrelated_state(value: u32, store: Store)
    requires store.globals.len() > 0, store.globals[0].mutable,
        value_type(store.globals[0].value) == ValueType::I32,
    ensures match wasm_global_roundtrip(value, store) {
        Transition::Return(results, updated) =>
            results == seq![Value::I32(value)] && updated.memories == store.memories
            && updated.globals.len() == store.globals.len()
            && updated.globals[0].value == Value::I32(value)
            && updated.globals[0].mutable == store.globals[0].mutable
            && (forall |i: int| 0 < i < store.globals.len()
                ==> #[trigger] updated.globals[i] == store.globals[i]),
        _ => false,
    },
{
    lemma_wasm_global_roundtrip(value, store);
    let globals = store.globals.update(0, Global { value: Value::I32(value), ..store.globals[0] });
    assert(globals[0].value == Value::I32(value) && globals[0].mutable == store.globals[0].mutable);
    assert forall |i: int| 0 < i < store.globals.len()
        implies globals[i] == store.globals[i] by {
        assert(i != 0);
    }
}

// Independent bit scans over the source width, not host intrinsics.
pub open spec fn count_set_bits(value: u64, width: nat) -> nat
    decreases width,
{
    if width == 0 { 0 } else {
        ((value & 1u64) as nat) + count_set_bits(value >> 1u64, (width - 1) as nat)
    }
}

pub open spec fn count_trailing_zero(value: u64, width: nat) -> nat
    decreases width,
{
    if width == 0 || (value & 1u64) != 0u64 { 0 } else {
        1 + count_trailing_zero(value >> 1u64, (width - 1) as nat)
    }
}

pub open spec fn count_leading_zero(value: u64, width: nat) -> nat
    decreases width,
{
    if width == 0 || ((value >> ((width - 1) as u64)) & 1u64) != 0u64 { 0 } else {
        1 + count_leading_zero(value, (width - 1) as nat)
    }
}

pub proof fn lemma_bit_counts_bound(value: u64, width: nat)
    requires width <= 64,
    ensures count_set_bits(value, width) <= width,
        count_trailing_zero(value, width) <= width,
        count_leading_zero(value, width) <= width,
    decreases width,
{
    if width > 0 {
        lemma_bit_counts_bound(value >> 1u64, (width - 1) as nat);
        lemma_bit_counts_bound(value, (width - 1) as nat);
        assert(value & 1u64 <= 1u64) by (bit_vector);
    }
}

pub proof fn lemma_bit_counts_zero(width: nat)
    requires width <= 64,
    ensures count_set_bits(0u64, width) == 0,
        count_trailing_zero(0u64, width) == width,
        count_leading_zero(0u64, width) == width,
    decreases width,
{
    if width > 0 {
        lemma_bit_counts_zero((width - 1) as nat);
        let shift = (width - 1) as u64;
        assert(0u64 >> shift == 0u64) by (bit_vector);
        assert(0u64 >> 1u64 == 0u64) by (bit_vector);
        assert(0u64 & 1u64 == 0u64) by (bit_vector);
    }
}

pub proof fn lemma_bit_counts_examples()
    ensures count_leading_zero(0x8000_0000_0000_0000u64, 64) == 0,
        count_leading_zero(0x8000_0000u64, 32) == 0,
        count_trailing_zero(1u64, 64) == 0,
        count_set_bits(1u64, 32) == 1,
{
    assert(0x8000_0000_0000_0000u64 >> 63u64 == 1u64) by (bit_vector);
    assert(0x8000_0000u64 >> 31u64 == 1u64) by (bit_vector);
    assert(1u64 & 1u64 == 1u64 && 1u64 >> 1u64 == 0u64) by (bit_vector);
    lemma_bit_counts_zero(31);
}

pub proof fn lemma_bit_count_width_result()
    ensures integer_unary_result(Instr::I32Clz, Value::I32(0u32)) == Some(Value::I32(32u32)),
        integer_unary_result(Instr::I32Ctz, Value::I32(0u32)) == Some(Value::I32(32u32)),
        integer_unary_result(Instr::I64Clz, Value::I64(0u64)) == Some(Value::I64(64u64)),
        integer_unary_result(Instr::I64Ctz, Value::I64(0u64)) == Some(Value::I64(64u64)),
        integer_unary_result(Instr::I64Popcnt, Value::I64(0u64)) == Some(Value::I64(0u64)),
{
    lemma_bit_counts_zero(32);
    lemma_bit_counts_zero(64);
}

// select consumes two already-evaluated, identically typed values and
// an i32 condition. Nonzero is true, including the unsigned high bit.
// Preservation of earlier effects is a separate optimizer obligation.
pub open spec fn select_value(then_value: Value, otherwise: Value, condition: u32) -> Option<Value> {
    if value_type(then_value) != value_type(otherwise) { None }
    else { Some(if condition != 0u32 { then_value } else { otherwise }) }
}

pub open spec fn execute_select(frame: Frame) -> Transition {
    let len = frame.stack.len();
    if len < 3 { Transition::Invalid } else {
        match frame.stack[(len - 1) as int] {
            Value::I32(condition) => match select_value(
                frame.stack[(len - 3) as int], frame.stack[(len - 2) as int], condition
            ) {
                Some(value) => advance(frame, frame.stack.subrange(0, (len - 3) as int).push(value)),
                None => Transition::Invalid,
            },
            _ => Transition::Invalid,
        }
    }
}

pub open spec fn select_function(ty: ValueType) -> Function {
    Function {
        local_types: seq![ty, ty, ValueType::I32],
        results: seq![ty],
        code: seq![Instr::LocalGet(0), Instr::LocalGet(1), Instr::LocalGet(2), Instr::Select, Instr::End],
    }
}

pub open spec fn wasm_select(then_value: Value, otherwise: Value, condition: u32, store: Store) -> Transition {
    eval_steps(
        select_function(value_type(then_value)),
        Frame { pc: 0, locals: seq![then_value, otherwise, Value::I32(condition)],
            stack: Seq::empty(), store },
        5,
    )
}

pub proof fn lemma_wasm_select(then_value: Value, otherwise: Value, condition: u32, store: Store)
    ensures match select_value(then_value, otherwise, condition) {
        Some(value) => wasm_select(then_value, otherwise, condition, store)
            == Transition::Return(seq![value], store),
        None => wasm_select(then_value, otherwise, condition, store) == Transition::Invalid,
    },
{
    let f = select_function(value_type(then_value));
    let c = Value::I32(condition);
    let s0 = Frame { pc: 0, locals: seq![then_value, otherwise, c], stack: Seq::empty(), store };
    let s1 = Frame { pc: 1, stack: seq![then_value], ..s0 };
    assert(s0.locals[0] == then_value && s0.locals[1] == otherwise && s0.locals[2] == c);
    assert(wasm_step(f, s0) == Transition::Next(s1));
    if value_type(then_value) != value_type(otherwise) {
        assert(wasm_step(f, s1) == Transition::Invalid);
        assert(eval_steps(f, s1, 4) == Transition::Invalid);
    } else {
        let s2 = Frame { pc: 2, stack: seq![then_value, otherwise], ..s1 };
        let s3 = Frame { pc: 3, stack: seq![then_value, otherwise, c], ..s2 };
        let selected = if condition != 0u32 { then_value } else { otherwise };
        let s4 = Frame { pc: 4, stack: seq![selected], ..s3 };
        assert(s1.stack.push(otherwise) =~= s2.stack);
        assert(wasm_step(f, s1) == Transition::Next(s2));
        assert(s2.stack.push(c) =~= s3.stack);
        assert(wasm_step(f, s2) == Transition::Next(s3));
        assert(s3.stack[0] == then_value && s3.stack[1] == otherwise && s3.stack[2] == c);
        assert(s3.stack.subrange(0, 0) =~= Seq::<Value>::empty());
        assert(wasm_step(f, s3) == Transition::Next(s4));
        assert(value_type(selected) == value_type(then_value));
        assert(typed_values(s4.stack, f.results));
        assert(wasm_step(f, s4) == Transition::Return(seq![selected], store));
        assert(eval_steps(f, s4, 1) == Transition::Return(seq![selected], store));
        assert(eval_steps(f, s3, 2) == eval_steps(f, s4, 1));
        assert(eval_steps(f, s2, 3) == eval_steps(f, s3, 2));
        assert(eval_steps(f, s1, 4) == eval_steps(f, s2, 3));
    }
    assert(eval_steps(f, s0, 5) == eval_steps(f, s1, 4));
}


// Generic integer memory opcodes, while retaining the first i32 full
// load/store API for existing emitted-artifact consumers.
pub ghost enum IntegerLoadKind {
    I32Full,
    I32Load8S,
    I32Load8U,
    I32Load16S,
    I32Load16U,
    I64Full,
    I64Load8S,
    I64Load8U,
    I64Load16S,
    I64Load16U,
    I64Load32S,
    I64Load32U,
}
pub ghost enum IntegerStoreKind {
    I32Full,
    I32Store8,
    I32Store16,
    I64Full,
    I64Store8,
    I64Store16,
    I64Store32,
}
pub open spec fn integer_load_width(kind: IntegerLoadKind) -> nat {
    match kind {
        IntegerLoadKind::I32Full => 4,
        IntegerLoadKind::I32Load8S => 1,
        IntegerLoadKind::I32Load8U => 1,
        IntegerLoadKind::I32Load16S => 2,
        IntegerLoadKind::I32Load16U => 2,
        IntegerLoadKind::I64Full => 8,
        IntegerLoadKind::I64Load8S => 1,
        IntegerLoadKind::I64Load8U => 1,
        IntegerLoadKind::I64Load16S => 2,
        IntegerLoadKind::I64Load16U => 2,
        IntegerLoadKind::I64Load32S => 4,
        IntegerLoadKind::I64Load32U => 4,
    }
}
pub open spec fn integer_store_width(kind: IntegerStoreKind) -> nat {
    match kind {
        IntegerStoreKind::I32Full => 4,
        IntegerStoreKind::I32Store8 => 1,
        IntegerStoreKind::I32Store16 => 2,
        IntegerStoreKind::I64Full => 8,
        IntegerStoreKind::I64Store8 => 1,
        IntegerStoreKind::I64Store16 => 2,
        IntegerStoreKind::I64Store32 => 4,
    }
}
pub open spec fn integer_load_result_type(kind: IntegerLoadKind) -> ValueType {
    match kind {
        IntegerLoadKind::I32Full => ValueType::I32,
        IntegerLoadKind::I32Load8S => ValueType::I32,
        IntegerLoadKind::I32Load8U => ValueType::I32,
        IntegerLoadKind::I32Load16S => ValueType::I32,
        IntegerLoadKind::I32Load16U => ValueType::I32,
        IntegerLoadKind::I64Full => ValueType::I64,
        IntegerLoadKind::I64Load8S => ValueType::I64,
        IntegerLoadKind::I64Load8U => ValueType::I64,
        IntegerLoadKind::I64Load16S => ValueType::I64,
        IntegerLoadKind::I64Load16U => ValueType::I64,
        IntegerLoadKind::I64Load32S => ValueType::I64,
        IntegerLoadKind::I64Load32U => ValueType::I64,
    }
}
pub open spec fn integer_store_value_type(kind: IntegerStoreKind) -> ValueType {
    match kind {
        IntegerStoreKind::I32Full => ValueType::I32,
        IntegerStoreKind::I32Store8 => ValueType::I32,
        IntegerStoreKind::I32Store16 => ValueType::I32,
        IntegerStoreKind::I64Full => ValueType::I64,
        IntegerStoreKind::I64Store8 => ValueType::I64,
        IntegerStoreKind::I64Store16 => ValueType::I64,
        IntegerStoreKind::I64Store32 => ValueType::I64,
    }
}

pub open spec fn valid_integer_memory_width(width: nat) -> bool {
    width == 1 || width == 2 || width == 4 || width == 8
}

pub open spec fn low_memory_word(value: u64, width: nat) -> u64 {
    if width == 1 { value & 0xffu64 }
    else if width == 2 { value & 0xffffu64 }
    else if width == 4 { value & 0xffff_ffffu64 }
    else if width == 8 { value }
    else { 0u64 }
}

pub open spec fn word_byte(value: u64, index: nat) -> u8 {
    (value >> ((8 * index) as u64)) as u8
}

pub open spec fn le_byte(bytes: Seq<u8>, start: nat, index: nat) -> u64 {
    (bytes[(start + index) as int] as u64) << ((8 * index) as u64)
}

pub open spec fn load_le_width(bytes: Seq<u8>, start: nat, width: nat) -> Option<u64> {
    if !valid_integer_memory_width(width) || start + width > bytes.len() { None } else {
        if width == 1 { Some(le_byte(bytes, start, 0)) }
        else if width == 2 { Some(le_byte(bytes, start, 0) | le_byte(bytes, start, 1)) }
        else if width == 4 {
            Some(le_byte(bytes, start, 0) | le_byte(bytes, start, 1)
                | le_byte(bytes, start, 2) | le_byte(bytes, start, 3))
        } else {
            Some(le_byte(bytes, start, 0) | le_byte(bytes, start, 1)
                | le_byte(bytes, start, 2) | le_byte(bytes, start, 3)
                | le_byte(bytes, start, 4) | le_byte(bytes, start, 5)
                | le_byte(bytes, start, 6) | le_byte(bytes, start, 7))
        }
    }
}

pub open spec fn store_le_width(bytes: Seq<u8>, start: nat, width: nat, value: u64) -> Option<Seq<u8>> {
    if !valid_integer_memory_width(width) || start + width > bytes.len() { None }
    else {
        Some(Seq::new(bytes.len(), |i: int| if start <= i < start + width {
            word_byte(value, (i - start) as nat)
        } else { bytes[i] }))
    }
}

// Sign extension takes the sign of the loaded low-width pattern, not
// the sign of the full register or address. All supported unsigned
// loads narrow to the loaded width before the target conversion.
pub open spec fn integer_load_value(kind: IntegerLoadKind, raw: u64) -> Value {
    match kind {
        IntegerLoadKind::I32Full => Value::I32(low_memory_word(raw, 4) as u32),
        IntegerLoadKind::I32Load8S => Value::I32((signed_low(raw as int, 256) % 4294967296) as u32),
        IntegerLoadKind::I32Load8U => Value::I32(low_memory_word(raw, 1) as u32),
        IntegerLoadKind::I32Load16S => Value::I32((signed_low(raw as int, 65536) % 4294967296) as u32),
        IntegerLoadKind::I32Load16U => Value::I32(low_memory_word(raw, 2) as u32),
        IntegerLoadKind::I64Full => Value::I64(low_memory_word(raw, 8)),
        IntegerLoadKind::I64Load8S => Value::I64((signed_low(raw as int, 256) % 18446744073709551616) as u64),
        IntegerLoadKind::I64Load8U => Value::I64(low_memory_word(raw, 1)),
        IntegerLoadKind::I64Load16S => Value::I64((signed_low(raw as int, 65536) % 18446744073709551616) as u64),
        IntegerLoadKind::I64Load16U => Value::I64(low_memory_word(raw, 2)),
        IntegerLoadKind::I64Load32S => Value::I64((signed_low(raw as int, 4294967296) % 18446744073709551616) as u64),
        IntegerLoadKind::I64Load32U => Value::I64(low_memory_word(raw, 4)),
    }
}

pub open spec fn integer_store_bits(kind: IntegerStoreKind, input: Value) -> Option<u64> {
    match (integer_store_value_type(kind), input) {
        (ValueType::I32, Value::I32(value)) => Some(value as u64),
        (ValueType::I64, Value::I64(value)) => Some(value),
        _ => None,
    }
}

#[verifier::opaque]
pub open spec fn execute_integer_load(frame: Frame, kind: IntegerLoadKind, arg: MemArg) -> Transition {
    if frame.stack.len() < 1 || arg.memory >= frame.store.memories.len() { Transition::Invalid }
    else {
        let bytes = frame.store.memories[arg.memory as int];
        let top = (frame.stack.len() - 1) as int;
        if !valid_memory_arg(bytes, arg) { Transition::Invalid } else {
            match address_value(frame.stack[top], arg.address_type) {
                None => Transition::Invalid,
                Some(base) => match load_le_width(bytes, base + arg.offset, integer_load_width(kind)) {
                    None => Transition::Trap(TrapKind::MemoryOutOfBounds, frame.store),
                    Some(raw) => advance(frame, frame.stack.subrange(0, top).push(integer_load_value(kind, raw))),
                },
            }
        }
    }
}

#[verifier::opaque]
pub open spec fn execute_integer_store(frame: Frame, kind: IntegerStoreKind, arg: MemArg) -> Transition {
    if frame.stack.len() < 2 || arg.memory >= frame.store.memories.len() { Transition::Invalid }
    else {
        let bytes = frame.store.memories[arg.memory as int];
        let addr = (frame.stack.len() - 2) as int;
        let top = (frame.stack.len() - 1) as int;
        if !valid_memory_arg(bytes, arg) { Transition::Invalid } else {
            match (address_value(frame.stack[addr], arg.address_type), integer_store_bits(kind, frame.stack[top])) {
                (Some(base), Some(raw)) => match store_le_width(bytes, base + arg.offset, integer_store_width(kind), raw) {
                    None => Transition::Trap(TrapKind::MemoryOutOfBounds, frame.store),
                    Some(written) => Transition::Next(Frame {
                        pc: frame.pc + 1,
                        stack: frame.stack.subrange(0, addr),
                        store: Store { memories: frame.store.memories.update(arg.memory as int, written), ..frame.store },
                        ..frame
                    }),
                },
                _ => Transition::Invalid,
            }
        }
    }
}

pub proof fn lemma_le_width_roundtrip(bytes: Seq<u8>, start: nat, width: nat, value: u64)
    requires valid_integer_memory_width(width), start + width <= bytes.len(),
    ensures match store_le_width(bytes, start, width, value) {
        Some(written) => written.len() == bytes.len()
            && load_le_width(written, start, width) == Some(low_memory_word(value, width))
            && (forall |i: int| 0 <= i < bytes.len() && (i < start || i >= start + width)
                ==> #[trigger] written[i] == bytes[i]),
        None => false,
    },
{
    let written = store_le_width(bytes, start, width, value).unwrap();
    assert(written.len() == bytes.len());
    assert forall |i: int| 0 <= i < bytes.len() && (i < start || i >= start + width)
        implies written[i] == bytes[i] by {}
    assert forall |i: int| 0 <= i < width implies
        #[trigger] written[(start as int) + i] == word_byte(value, i as nat) by {}
    if width == 1 {
        assert(written[(start + 0) as int] == (value >> 0u64) as u8);
        assert((((value >> 0u64) as u8 as u64) << 0u64) == value & 0xffu64) by (bit_vector);
        assert(load_le_width(written, start, 1) == Some(low_memory_word(value, 1)));
    } else if width == 2 {
        assert(written[(start + 0) as int] == (value >> 0u64) as u8);
        assert(written[(start + 1) as int] == (value >> 8u64) as u8);
        assert((((value >> 0u64) as u8 as u64) << 0u64) | (((value >> 8u64) as u8 as u64) << 8u64) == value & 0xffffu64) by (bit_vector);
        assert(load_le_width(written, start, 2) == Some(low_memory_word(value, 2)));
    } else if width == 4 {
        assert(written[(start + 0) as int] == (value >> 0u64) as u8);
        assert(written[(start + 1) as int] == (value >> 8u64) as u8);
        assert(written[(start + 2) as int] == (value >> 16u64) as u8);
        assert(written[(start + 3) as int] == (value >> 24u64) as u8);
        assert((((value >> 0u64) as u8 as u64) << 0u64) | (((value >> 8u64) as u8 as u64) << 8u64) | (((value >> 16u64) as u8 as u64) << 16u64) | (((value >> 24u64) as u8 as u64) << 24u64) == value & 0xffffffffu64) by (bit_vector);
        assert(load_le_width(written, start, 4) == Some(low_memory_word(value, 4)));
    } else {
        assert(width == 8);
        assert(written[(start + 0) as int] == (value >> 0u64) as u8);
        assert(written[(start + 1) as int] == (value >> 8u64) as u8);
        assert(written[(start + 2) as int] == (value >> 16u64) as u8);
        assert(written[(start + 3) as int] == (value >> 24u64) as u8);
        assert(written[(start + 4) as int] == (value >> 32u64) as u8);
        assert(written[(start + 5) as int] == (value >> 40u64) as u8);
        assert(written[(start + 6) as int] == (value >> 48u64) as u8);
        assert(written[(start + 7) as int] == (value >> 56u64) as u8);
        assert((((value >> 0u64) as u8 as u64) << 0u64) | (((value >> 8u64) as u8 as u64) << 8u64) | (((value >> 16u64) as u8 as u64) << 16u64) | (((value >> 24u64) as u8 as u64) << 24u64) | (((value >> 32u64) as u8 as u64) << 32u64) | (((value >> 40u64) as u8 as u64) << 40u64) | (((value >> 48u64) as u8 as u64) << 48u64) | (((value >> 56u64) as u8 as u64) << 56u64) == value) by (bit_vector);
        assert(load_le_width(written, start, 8) == Some(low_memory_word(value, 8)));
    }
}

pub proof fn lemma_integer_load_oob(frame: Frame, kind: IntegerLoadKind, arg: MemArg, base: nat)
    requires frame.stack.len() >= 1, arg.memory < frame.store.memories.len(),
        valid_memory_arg(frame.store.memories[arg.memory as int], arg),
        address_value(frame.stack[(frame.stack.len() - 1) as int], arg.address_type) == Some(base),
        base + arg.offset + integer_load_width(kind) > frame.store.memories[arg.memory as int].len(),
    ensures execute_integer_load(frame, kind, arg) == Transition::Trap(TrapKind::MemoryOutOfBounds, frame.store),
{
    reveal(execute_integer_load);
}

pub proof fn lemma_integer_store_oob(frame: Frame, kind: IntegerStoreKind, arg: MemArg, base: nat, raw: u64)
    requires frame.stack.len() >= 2, arg.memory < frame.store.memories.len(),
        valid_memory_arg(frame.store.memories[arg.memory as int], arg),
        address_value(frame.stack[(frame.stack.len() - 2) as int], arg.address_type) == Some(base),
        integer_store_bits(kind, frame.stack[(frame.stack.len() - 1) as int]) == Some(raw),
        base + arg.offset + integer_store_width(kind) > frame.store.memories[arg.memory as int].len(),
    ensures execute_integer_store(frame, kind, arg) == Transition::Trap(TrapKind::MemoryOutOfBounds, frame.store),
{
    reveal(execute_integer_store);
}

pub proof fn lemma_integer_store_exact(frame: Frame, kind: IntegerStoreKind, arg: MemArg, base: nat, raw: u64)
    requires frame.stack.len() >= 2, arg.memory < frame.store.memories.len(),
        valid_memory_arg(frame.store.memories[arg.memory as int], arg),
        address_value(frame.stack[(frame.stack.len() - 2) as int], arg.address_type) == Some(base),
        integer_store_bits(kind, frame.stack[(frame.stack.len() - 1) as int]) == Some(raw),
        base + arg.offset + integer_store_width(kind) <= frame.store.memories[arg.memory as int].len(),
    ensures match execute_integer_store(frame, kind, arg) {
        Transition::Next(next) => next.pc == frame.pc + 1 && next.locals == frame.locals
            && next.stack == frame.stack.subrange(0, (frame.stack.len() - 2) as int)
            && next.store.globals == frame.store.globals
            && next.store.memories.len() == frame.store.memories.len()
            && next.store.memories[arg.memory as int].len() == frame.store.memories[arg.memory as int].len()
            && load_le_width(next.store.memories[arg.memory as int], base + arg.offset, integer_store_width(kind))
                == Some(low_memory_word(raw, integer_store_width(kind)))
            && (forall |i: int| 0 <= i < frame.store.memories.len() && i != arg.memory
                ==> #[trigger] next.store.memories[i] == frame.store.memories[i])
            && (forall |i: int| 0 <= i < frame.store.memories[arg.memory as int].len()
                && (i < base + arg.offset || i >= base + arg.offset + integer_store_width(kind))
                ==> #[trigger] next.store.memories[arg.memory as int][i] == frame.store.memories[arg.memory as int][i]),
        _ => false,
    },
{
    reveal(execute_integer_store);
    let bytes = frame.store.memories[arg.memory as int];
    let width = integer_store_width(kind);
    assert(valid_integer_memory_width(width));
    lemma_le_width_roundtrip(bytes, base + arg.offset, width, raw);
    let written = store_le_width(bytes, base + arg.offset, width, raw).unwrap();
    let memories = frame.store.memories.update(arg.memory as int, written);
    assert(memories[arg.memory as int] == written);
    assert forall |i: int| 0 <= i < frame.store.memories.len() && i != arg.memory
        implies #[trigger] memories[i] == frame.store.memories[i] by {
        assert(i != arg.memory as int);
    }
}

pub proof fn lemma_integer_load_exact(frame: Frame, kind: IntegerLoadKind, arg: MemArg, base: nat)
    requires frame.stack.len() >= 1, arg.memory < frame.store.memories.len(),
        valid_memory_arg(frame.store.memories[arg.memory as int], arg),
        address_value(frame.stack[(frame.stack.len() - 1) as int], arg.address_type) == Some(base),
        base + arg.offset + integer_load_width(kind) <= frame.store.memories[arg.memory as int].len(),
    ensures match execute_integer_load(frame, kind, arg) {
        Transition::Next(next) => next.pc == frame.pc + 1 && next.locals == frame.locals
            && next.store == frame.store
            && next.stack == frame.stack.subrange(0, (frame.stack.len() - 1) as int).push(
                integer_load_value(kind, load_le_width(frame.store.memories[arg.memory as int],
                    base + arg.offset, integer_load_width(kind)).unwrap()))
            && value_type(next.stack.last()) == integer_load_result_type(kind),
        _ => false,
    },
{
    reveal(execute_integer_load);
    let bytes = frame.store.memories[arg.memory as int];
    assert(valid_integer_memory_width(integer_load_width(kind)));
    let raw = load_le_width(bytes, base + arg.offset, integer_load_width(kind)).unwrap();
    let prefix = frame.stack.subrange(0, (frame.stack.len() - 1) as int);
    assert(prefix.push(integer_load_value(kind, raw)).last() == integer_load_value(kind, raw));
}

pub proof fn lemma_integer_memory_sign_examples()
    ensures
        integer_load_value(IntegerLoadKind::I32Load8S, 0x80u64) == Value::I32(0xffff_ff80u32),
        integer_load_value(IntegerLoadKind::I32Load8U, 0x80u64) == Value::I32(0x80u32),
        integer_load_value(IntegerLoadKind::I32Load16S, 0x8000u64) == Value::I32(0xffff_8000u32),
        integer_load_value(IntegerLoadKind::I64Load8S, 0x80u64) == Value::I64(0xffff_ffff_ffff_ff80u64),
        integer_load_value(IntegerLoadKind::I64Load16S, 0x8000u64) == Value::I64(0xffff_ffff_ffff_8000u64),
        integer_load_value(IntegerLoadKind::I64Load32S, 0x8000_0000u64) == Value::I64(0xffff_ffff_8000_0000u64),
        integer_load_value(IntegerLoadKind::I64Load32U, 0x8000_0000u64) == Value::I64(0x8000_0000u64),
        integer_load_value(IntegerLoadKind::I64Full, 0x1234_5678_9abc_def0u64) == Value::I64(0x1234_5678_9abc_def0u64),
{
    assert(0x80u64 & 0xffu64 == 0x80u64) by (bit_vector);
    assert(0x8000_0000u64 & 0xffff_ffffu64 == 0x8000_0000u64) by (bit_vector);
}

// The generic source roundtrip is a single typed store and load at the
// same resolved address, with equal byte widths. Integer source/result
// widths can differ (e.g. i64.store8 followed by i32.load8_s).
pub open spec fn integer_memory_roundtrip_function(
    arg: MemArg, store_kind: IntegerStoreKind, load_kind: IntegerLoadKind,
) -> Function {
    Function {
        local_types: seq![arg.address_type, integer_store_value_type(store_kind)],
        results: seq![integer_load_result_type(load_kind)],
        code: seq![Instr::LocalGet(0), Instr::LocalGet(1), Instr::IntegerStore(store_kind, arg),
            Instr::LocalGet(0), Instr::IntegerLoad(load_kind, arg), Instr::End],
    }
}

pub open spec fn wasm_integer_memory_roundtrip(
    arg: MemArg, store_kind: IntegerStoreKind, load_kind: IntegerLoadKind,
    address: Value, input: Value, store: Store,
) -> Transition {
    eval_steps(
        integer_memory_roundtrip_function(arg, store_kind, load_kind),
        Frame { pc: 0, locals: seq![address, input], stack: Seq::empty(), store },
        6,
    )
}

pub proof fn lemma_wasm_integer_memory_roundtrip(
    arg: MemArg, store_kind: IntegerStoreKind, load_kind: IntegerLoadKind,
    address: Value, input: Value, store: Store, base: nat, raw: u64,
)
    requires integer_store_width(store_kind) == integer_load_width(load_kind),
        address_value(address, arg.address_type) == Some(base),
        integer_store_bits(store_kind, input) == Some(raw),
        arg.memory < store.memories.len(), valid_memory_arg(store.memories[arg.memory as int], arg),
    ensures if base + arg.offset + integer_store_width(store_kind) > store.memories[arg.memory as int].len()
        {
            wasm_integer_memory_roundtrip(arg, store_kind, load_kind, address, input, store)
                == Transition::Trap(TrapKind::MemoryOutOfBounds, store)
        } else {
            wasm_integer_memory_roundtrip(arg, store_kind, load_kind, address, input, store)
                == Transition::Return(
                    seq![integer_load_value(load_kind, low_memory_word(raw, integer_store_width(store_kind)))],
                    Store { memories: store.memories.update(arg.memory as int,
                        store_le_width(store.memories[arg.memory as int], base + arg.offset,
                            integer_store_width(store_kind), raw).unwrap()), ..store }
                )
        },
{
    reveal(execute_integer_store);
    reveal(execute_integer_load);
    let f = integer_memory_roundtrip_function(arg, store_kind, load_kind);
    let width = integer_store_width(store_kind);
    let bytes = store.memories[arg.memory as int];
    assert(valid_integer_memory_width(width));
    assert(value_type(address) == arg.address_type);
    assert(value_type(input) == integer_store_value_type(store_kind));
    let s0 = Frame { pc: 0, locals: seq![address, input], stack: Seq::empty(), store };
    let s1 = Frame { pc: 1, stack: seq![address], ..s0 };
    let s2 = Frame { pc: 2, stack: seq![address, input], ..s1 };
    assert(s0.locals[0] == address && s0.locals[1] == input);
    assert(wasm_step(f, s0) == Transition::Next(s1));
    assert(s1.stack.push(input) =~= s2.stack);
    assert(wasm_step(f, s1) == Transition::Next(s2));
    assert(s2.stack[0] == address && s2.stack[1] == input);
    assert(s2.stack.subrange(0, 0) =~= Seq::<Value>::empty());
    if base + arg.offset + width > bytes.len() {
        lemma_integer_store_oob(s2, store_kind, arg, base, raw);
        assert(wasm_step(f, s2) == Transition::Trap(TrapKind::MemoryOutOfBounds, store));
        assert(eval_steps(f, s2, 4) == Transition::Trap(TrapKind::MemoryOutOfBounds, store));
    } else {
        lemma_le_width_roundtrip(bytes, base + arg.offset, width, raw);
        let written = store_le_width(bytes, base + arg.offset, width, raw).unwrap();
        let updated = Store { memories: store.memories.update(arg.memory as int, written), ..store };
        let value = integer_load_value(load_kind, low_memory_word(raw, width));
        let s3 = Frame { pc: 3, stack: Seq::empty(), store: updated, ..s2 };
        let s4 = Frame { pc: 4, stack: seq![address], ..s3 };
        let s5 = Frame { pc: 5, stack: seq![value], ..s4 };
        assert(wasm_step(f, s2) == Transition::Next(s3));
        assert(wasm_step(f, s3) == Transition::Next(s4));
        assert(s4.stack[0] == address);
        assert(updated.memories[arg.memory as int] == written);
        assert(written.len() == bytes.len());
        assert(valid_memory_arg(written, arg));
        assert(load_le_width(written, base + arg.offset, width) == Some(low_memory_word(raw, width)));
        assert(s4.stack.subrange(0, 0).push(value) =~= s5.stack);
        assert(wasm_step(f, s4) == Transition::Next(s5));
        assert(value_type(value) == integer_load_result_type(load_kind));
        assert(typed_values(s5.stack, f.results));
        assert(wasm_step(f, s5) == Transition::Return(seq![value], updated));
        assert(eval_steps(f, s5, 1) == Transition::Return(seq![value], updated));
        assert(eval_steps(f, s4, 2) == eval_steps(f, s5, 1));
        assert(eval_steps(f, s3, 3) == eval_steps(f, s4, 2));
        assert(eval_steps(f, s2, 4) == eval_steps(f, s3, 3));
    }
    assert(eval_steps(f, s1, 5) == eval_steps(f, s2, 4));
    assert(eval_steps(f, s0, 6) == eval_steps(f, s1, 5));
}

// Both address widths use mathematical effective addresses. No carry
// out of the address width can be mistaken for an access at zero.
pub proof fn lemma_all_width_effective_address_no_wrap(bytes: Seq<u8>, width: nat, raw: u64)
    requires valid_integer_memory_width(width),
    ensures bytes.len() <= 4294967296 ==> load_le_width(bytes, 4294967295 + 1, width) == None
        && store_le_width(bytes, 4294967295 + 1, width, raw) == None,
        bytes.len() <= 18446744073709551616 ==> load_le_width(bytes, 18446744073709551615 + 1, width) == None
        && store_le_width(bytes, 18446744073709551615 + 1, width, raw) == None,
{
}

pub proof fn lemma_full_i32_memory_legacy_equivalence(bytes: Seq<u8>, start: nat, value: u32)
    ensures load_le_width(bytes, start, 4) == match load_le_i32(bytes, start) {
        Some(v) => Some(v as u64), None => None,
    },
        store_le_width(bytes, start, 4, value as u64) == store_le_i32(bytes, start, value),
{
    if start + 4 <= bytes.len() {
        let a = start as int;
        let b0 = bytes[a];
        let b1 = bytes[a + 1];
        let b2 = bytes[a + 2];
        let b3 = bytes[a + 3];
        assert((b0 as u64) << 0u64 == b0 as u64) by (bit_vector);
        assert(le_byte(bytes, start, 0) == b0 as u64);
        assert(le_byte(bytes, start, 1) == (b1 as u64) << 8u64);
        assert(le_byte(bytes, start, 2) == (b2 as u64) << 16u64);
        assert(le_byte(bytes, start, 3) == (b3 as u64) << 24u64);
        let wide = (b0 as u64) | ((b1 as u64) << 8u64) | ((b2 as u64) << 16u64) | ((b3 as u64) << 24u64);
        let narrow = (b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32);
        assert(load_le_width(bytes, start, 4) == Some(wide));
        assert(load_le_i32(bytes, start) == Some(narrow));
        assert((b0 as u64) | ((b1 as u64) << 8u64) | ((b2 as u64) << 16u64) | ((b3 as u64) << 24u64)
            == ((b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)) as u64)
            by (bit_vector);
        assert(wide == narrow as u64);
        let old = store_le_i32(bytes, start, value).unwrap();
        let new = store_le_width(bytes, start, 4, value as u64).unwrap();
        assert(old.len() == bytes.len() && new.len() == bytes.len());
        assert forall |i: int| 0 <= i < bytes.len()
            implies new[i] == old[i] by {
            if i == a {
                assert(new[i] == word_byte(value as u64, 0));
                assert(old[i] == value as u8);
                assert((value as u64) >> 0u64 == value as u64) by (bit_vector);
                assert((value as u64) as u8 == value as u8) by (bit_vector);
            } else if i == a + 1 {
                assert(new[i] == word_byte(value as u64, 1));
                assert(old[i] == (value >> 8u32) as u8);
                assert(((value as u64) >> 8u64) as u8 == (value >> 8u32) as u8) by (bit_vector);
            } else if i == a + 2 {
                assert(new[i] == word_byte(value as u64, 2));
                assert(old[i] == (value >> 16u32) as u8);
                assert(((value as u64) >> 16u64) as u8 == (value >> 16u32) as u8) by (bit_vector);
            } else if i == a + 3 {
                assert(new[i] == word_byte(value as u64, 3));
                assert(old[i] == (value >> 24u32) as u8);
                assert(((value as u64) >> 24u64) as u8 == (value >> 24u32) as u8) by (bit_vector);
            } else {
                assert(i < a || i >= a + 4);
                assert(old[i] == bytes[i] && new[i] == bytes[i]);
            }
        }
        assert(new =~= old);
    }
}


// Additional structured-control transfers over a previously validated
// source CFG. Resolving the branch table's labels and proving that all
// its label types agree are still separate validation/lowering tasks.
pub ghost enum ExtraControlOp {
    Nop,
    LocalTee(nat),
    Return,
    Unreachable,
    BrTable(Seq<Label>, Label),
}

pub open spec fn selected_branch_label(index: u32, labels: Seq<Label>, default: Label) -> Label {
    if (index as nat) < labels.len() { labels[index as int] } else { default }
}

#[verifier::opaque]
pub open spec fn execute_extra_control(function: Function, frame: Frame, op: ExtraControlOp) -> Transition {
    match op {
        ExtraControlOp::Nop => advance(frame, frame.stack),
        ExtraControlOp::Unreachable => Transition::Trap(TrapKind::Unreachable, frame.store),
        ExtraControlOp::LocalTee(index) => {
            if index < frame.locals.len() && index < function.local_types.len() && frame.stack.len() > 0 {
                let top = frame.stack.last();
                if value_type(top) == function.local_types[index as int] {
                    Transition::Next(Frame { pc: frame.pc + 1,
                        locals: frame.locals.update(index as int, top), ..frame })
                } else { Transition::Invalid }
            } else { Transition::Invalid }
        },
        ExtraControlOp::Return => if frame.stack.len() < function.results.len() {
            Transition::Invalid
        } else {
            let results = frame.stack.subrange(
                (frame.stack.len() - function.results.len()) as int, frame.stack.len() as int,
            );
            if typed_values(results, function.results) { Transition::Return(results, frame.store) }
            else { Transition::Invalid }
        },
        ExtraControlOp::BrTable(labels, default) => if frame.stack.len() == 0 {
            Transition::Invalid
        } else {
            let top = (frame.stack.len() - 1) as int;
            match frame.stack[top] {
                Value::I32(index) => branch(
                    Frame { stack: frame.stack.subrange(0, top), ..frame },
                    selected_branch_label(index, labels, default), function.code.len(),
                ),
                _ => Transition::Invalid,
            }
        },
    }
}

pub proof fn lemma_nop_transition(function: Function, frame: Frame)
    requires frame.pc < function.code.len(),
        function.code[frame.pc as int] == Instr::ExtraControl(ExtraControlOp::Nop),
    ensures wasm_step(function, frame) == Transition::Next(Frame { pc: frame.pc + 1, ..frame }),
{
    reveal(execute_extra_control);
}

pub proof fn lemma_unreachable_transition(function: Function, frame: Frame)
    requires frame.pc < function.code.len(),
        function.code[frame.pc as int] == Instr::ExtraControl(ExtraControlOp::Unreachable),
    ensures wasm_step(function, frame) == Transition::Trap(TrapKind::Unreachable, frame.store),
{
    reveal(execute_extra_control);
}

pub proof fn lemma_local_tee_transition(function: Function, frame: Frame, index: nat)
    requires frame.pc < function.code.len(),
        function.code[frame.pc as int] == Instr::ExtraControl(ExtraControlOp::LocalTee(index)),
        index < frame.locals.len(), index < function.local_types.len(), frame.stack.len() > 0,
        value_type(frame.stack.last()) == function.local_types[index as int],
    ensures wasm_step(function, frame) == Transition::Next(Frame { pc: frame.pc + 1,
        locals: frame.locals.update(index as int, frame.stack.last()), ..frame }),
{
    reveal(execute_extra_control);
}

pub proof fn lemma_explicit_return_transition(function: Function, frame: Frame)
    requires frame.pc < function.code.len(),
        function.code[frame.pc as int] == Instr::ExtraControl(ExtraControlOp::Return),
        function.results.len() <= frame.stack.len(),
        typed_values(frame.stack.subrange((frame.stack.len() - function.results.len()) as int,
            frame.stack.len() as int), function.results),
    ensures wasm_step(function, frame) == Transition::Return(
        frame.stack.subrange((frame.stack.len() - function.results.len()) as int, frame.stack.len() as int),
        frame.store),
{
    reveal(execute_extra_control);
}

pub proof fn lemma_br_table_transition(
    function: Function, frame: Frame, labels: Seq<Label>, default: Label, index: u32,
)
    requires frame.pc < function.code.len(),
        function.code[frame.pc as int] == Instr::ExtraControl(ExtraControlOp::BrTable(labels, default)),
        frame.stack.len() > 0, frame.stack.last() == Value::I32(index),
    ensures wasm_step(function, frame) == branch(
        Frame { stack: frame.stack.subrange(0, (frame.stack.len() - 1) as int), ..frame },
        selected_branch_label(index, labels, default), function.code.len()),
{
    reveal(execute_extra_control);
    assert(frame.stack.last() == frame.stack[(frame.stack.len() - 1) as int]);
}

pub proof fn lemma_br_table_label_transfer(
    function: Function, frame: Frame, labels: Seq<Label>, default: Label, index: u32,
)
    requires frame.pc < function.code.len(),
        function.code[frame.pc as int] == Instr::ExtraControl(ExtraControlOp::BrTable(labels, default)),
        frame.stack.len() > 0, frame.stack.last() == Value::I32(index),
        selected_branch_label(index, labels, default).target < function.code.len(),
        selected_branch_label(index, labels, default).base + selected_branch_label(index, labels, default).types.len()
            <= frame.stack.len() - 1,
        typed_values(frame.stack.subrange(
            (frame.stack.len() - 1 - selected_branch_label(index, labels, default).types.len()) as int,
            (frame.stack.len() - 1) as int), selected_branch_label(index, labels, default).types),
    ensures wasm_step(function, frame) == Transition::Next(Frame {
        pc: selected_branch_label(index, labels, default).target,
        stack: frame.stack.subrange(0, selected_branch_label(index, labels, default).base as int)
            + frame.stack.subrange(
                (frame.stack.len() - 1 - selected_branch_label(index, labels, default).types.len()) as int,
                (frame.stack.len() - 1) as int),
        ..frame
    }),
{
    lemma_br_table_transition(function, frame, labels, default, index);
    let label = selected_branch_label(index, labels, default);
    let popped = Frame { stack: frame.stack.subrange(0, (frame.stack.len() - 1) as int), ..frame };
    assert(popped.stack.subrange(0, label.base as int) =~= frame.stack.subrange(0, label.base as int));
    assert(popped.stack.subrange((popped.stack.len() - label.types.len()) as int, popped.stack.len() as int)
        =~= frame.stack.subrange((frame.stack.len() - 1 - label.types.len()) as int, (frame.stack.len() - 1) as int));
    lemma_branch_transfer(popped, label, function.code.len());
}

pub proof fn lemma_br_table_default_unsigned(labels: Seq<Label>, default: Label)
    requires labels.len() <= 2147483648,
    ensures selected_branch_label(0x8000_0000u32, labels, default) == default,
{
}

// Bulk memory targets are resolved memory identities and address types
// (no per-operation memarg offset for fill/copy). Mixed memory.copy
// uses the smaller of the two address widths for its length operand.
pub ghost struct BulkTarget {
    pub memory: nat,
    pub address_type: ValueType,
}
pub ghost enum BulkMemoryOp {
    Fill(BulkTarget),
    Copy(BulkTarget, BulkTarget), // destination, source
}

pub open spec fn valid_bulk_target(store: Store, target: BulkTarget) -> bool {
    target.memory < store.memories.len()
    && match target.address_type {
        ValueType::I32 => store.memories[target.memory as int].len() <= 4294967296,
        ValueType::I64 => store.memories[target.memory as int].len() <= 18446744073709551616,
    }
}

pub open spec fn bulk_copy_length_type(dst: BulkTarget, src: BulkTarget) -> ValueType {
    match (dst.address_type, src.address_type) {
        (ValueType::I64, ValueType::I64) => ValueType::I64,
        _ => ValueType::I32,
    }
}

pub open spec fn copy_target_types_valid(store: Store, dst: BulkTarget, src: BulkTarget) -> bool {
    valid_bulk_target(store, dst) && valid_bulk_target(store, src)
        && (dst.memory == src.memory ==> dst.address_type == src.address_type)
}

pub open spec fn fill_bytes(bytes: Seq<u8>, start: nat, len: nat, value: u8) -> Option<Seq<u8>> {
    if start + len > bytes.len() { None }
    else { Some(Seq::new(bytes.len(), |i: int| if start <= i < start + len { value } else { bytes[i] })) }
}

// The old source sequence is a snapshot, so overlapping same-memory
// copies cannot smear a value. Range checks happen before any update,
// including zero-length operations whose start exceeds the memory size.
pub open spec fn copy_bytes(
    dest: Seq<u8>, source: Seq<u8>, dest_start: nat, source_start: nat, len: nat,
) -> Option<Seq<u8>> {
    if dest_start + len > dest.len() || source_start + len > source.len() { None }
    else { Some(Seq::new(dest.len(), |i: int| if dest_start <= i < dest_start + len {
        source[(source_start as int) + i - (dest_start as int)]
    } else { dest[i] })) }
}

#[verifier::opaque]
pub open spec fn execute_bulk_memory(frame: Frame, op: BulkMemoryOp) -> Transition {
    let h = frame.stack.len();
    if h < 3 { Transition::Invalid } else {
        let a = (h - 3) as int;
        let b = (h - 2) as int;
        let c = (h - 1) as int;
        match op {
            BulkMemoryOp::Fill(target) =>
                if !valid_bulk_target(frame.store, target) { Transition::Invalid }
                else {
                    match (address_value(frame.stack[a], target.address_type),
                        frame.stack[b], address_value(frame.stack[c], target.address_type)) {
                        (Some(start), Value::I32(value), Some(len)) =>
                            match fill_bytes(frame.store.memories[target.memory as int], start, len, value as u8) {
                                None => Transition::Trap(TrapKind::MemoryOutOfBounds, frame.store),
                                Some(written) => Transition::Next(Frame { pc: frame.pc + 1,
                                    stack: frame.stack.subrange(0, a),
                                    store: Store { memories: frame.store.memories.update(target.memory as int, written), ..frame.store },
                                    ..frame }),
                            },
                        _ => Transition::Invalid,
                    }
                },
            BulkMemoryOp::Copy(dst, src) =>
                if !copy_target_types_valid(frame.store, dst, src) { Transition::Invalid }
                else {
                    match (address_value(frame.stack[a], dst.address_type),
                        address_value(frame.stack[b], src.address_type),
                        address_value(frame.stack[c], bulk_copy_length_type(dst, src))) {
                        (Some(d), Some(s), Some(len)) =>
                            match copy_bytes(frame.store.memories[dst.memory as int],
                                    frame.store.memories[src.memory as int], d, s, len) {
                                None => Transition::Trap(TrapKind::MemoryOutOfBounds, frame.store),
                                Some(written) => Transition::Next(Frame { pc: frame.pc + 1,
                                    stack: frame.stack.subrange(0, a),
                                    store: Store { memories: frame.store.memories.update(dst.memory as int, written), ..frame.store },
                                    ..frame }),
                            },
                        _ => Transition::Invalid,
                    }
                },
        }
    }
}

pub proof fn lemma_bulk_fill_exact(
    frame: Frame, target: BulkTarget, start: nat, value: u32, len: nat,
)
    requires frame.stack.len() >= 3, valid_bulk_target(frame.store, target),
        address_value(frame.stack[(frame.stack.len() - 3) as int], target.address_type) == Some(start),
        frame.stack[(frame.stack.len() - 2) as int] == Value::I32(value),
        address_value(frame.stack[(frame.stack.len() - 1) as int], target.address_type) == Some(len),
        start + len <= frame.store.memories[target.memory as int].len(),
    ensures match execute_bulk_memory(frame, BulkMemoryOp::Fill(target)) {
        Transition::Next(next) => next.pc == frame.pc + 1 && next.locals == frame.locals
            && next.stack == frame.stack.subrange(0, (frame.stack.len() - 3) as int)
            && next.store.globals == frame.store.globals && next.store.memories.len() == frame.store.memories.len()
            && next.store.memories[target.memory as int].len() == frame.store.memories[target.memory as int].len()
            && (forall |i: int| 0 <= i < frame.store.memories.len() && i != target.memory
                ==> #[trigger] next.store.memories[i] == frame.store.memories[i])
            && (forall |i: int| start <= i < start + len
                ==> #[trigger] next.store.memories[target.memory as int][i] == value as u8)
            && (forall |i: int| 0 <= i < frame.store.memories[target.memory as int].len()
                && (i < start || i >= start + len)
                ==> #[trigger] next.store.memories[target.memory as int][i] == frame.store.memories[target.memory as int][i]),
        _ => false,
    },
{
    reveal(execute_bulk_memory);
    let bytes = frame.store.memories[target.memory as int];
    let written = fill_bytes(bytes, start, len, value as u8).unwrap();
    let memories = frame.store.memories.update(target.memory as int, written);
    assert(memories[target.memory as int] == written);
    assert forall |i: int| 0 <= i < frame.store.memories.len() && i != target.memory
        implies #[trigger] memories[i] == frame.store.memories[i] by {}
}

pub proof fn lemma_bulk_fill_oob(
    frame: Frame, target: BulkTarget, start: nat, value: u32, len: nat,
)
    requires frame.stack.len() >= 3, valid_bulk_target(frame.store, target),
        address_value(frame.stack[(frame.stack.len() - 3) as int], target.address_type) == Some(start),
        frame.stack[(frame.stack.len() - 2) as int] == Value::I32(value),
        address_value(frame.stack[(frame.stack.len() - 1) as int], target.address_type) == Some(len),
        start + len > frame.store.memories[target.memory as int].len(),
    ensures execute_bulk_memory(frame, BulkMemoryOp::Fill(target)) == Transition::Trap(TrapKind::MemoryOutOfBounds, frame.store),
{
    reveal(execute_bulk_memory);
}

pub proof fn lemma_bulk_copy_exact(
    frame: Frame, dst: BulkTarget, src: BulkTarget, d: nat, s: nat, len: nat,
)
    requires frame.stack.len() >= 3, copy_target_types_valid(frame.store, dst, src),
        address_value(frame.stack[(frame.stack.len() - 3) as int], dst.address_type) == Some(d),
        address_value(frame.stack[(frame.stack.len() - 2) as int], src.address_type) == Some(s),
        address_value(frame.stack[(frame.stack.len() - 1) as int], bulk_copy_length_type(dst, src)) == Some(len),
        d + len <= frame.store.memories[dst.memory as int].len(),
        s + len <= frame.store.memories[src.memory as int].len(),
    ensures match execute_bulk_memory(frame, BulkMemoryOp::Copy(dst, src)) {
        Transition::Next(next) => next.pc == frame.pc + 1 && next.locals == frame.locals
            && next.stack == frame.stack.subrange(0, (frame.stack.len() - 3) as int)
            && next.store.globals == frame.store.globals && next.store.memories.len() == frame.store.memories.len()
            && next.store.memories[dst.memory as int].len() == frame.store.memories[dst.memory as int].len()
            && (forall |i: int| 0 <= i < frame.store.memories.len() && i != dst.memory
                ==> #[trigger] next.store.memories[i] == frame.store.memories[i])
            && (forall |i: int| d <= i < d + len
                ==> #[trigger] next.store.memories[dst.memory as int][i] == frame.store.memories[src.memory as int][(s as int) + i - (d as int)])
            && (forall |i: int| 0 <= i < frame.store.memories[dst.memory as int].len()
                && (i < d || i >= d + len)
                ==> #[trigger] next.store.memories[dst.memory as int][i] == frame.store.memories[dst.memory as int][i]),
        _ => false,
    },
{
    reveal(execute_bulk_memory);
    let dest = frame.store.memories[dst.memory as int];
    let source = frame.store.memories[src.memory as int];
    let written = copy_bytes(dest, source, d, s, len).unwrap();
    let memories = frame.store.memories.update(dst.memory as int, written);
    assert(memories[dst.memory as int] == written);
    assert forall |i: int| 0 <= i < frame.store.memories.len() && i != dst.memory
        implies #[trigger] memories[i] == frame.store.memories[i] by {}
}

pub proof fn lemma_bulk_copy_oob(
    frame: Frame, dst: BulkTarget, src: BulkTarget, d: nat, s: nat, len: nat,
)
    requires frame.stack.len() >= 3, copy_target_types_valid(frame.store, dst, src),
        address_value(frame.stack[(frame.stack.len() - 3) as int], dst.address_type) == Some(d),
        address_value(frame.stack[(frame.stack.len() - 2) as int], src.address_type) == Some(s),
        address_value(frame.stack[(frame.stack.len() - 1) as int], bulk_copy_length_type(dst, src)) == Some(len),
        d + len > frame.store.memories[dst.memory as int].len()
            || s + len > frame.store.memories[src.memory as int].len(),
    ensures execute_bulk_memory(frame, BulkMemoryOp::Copy(dst, src)) == Transition::Trap(TrapKind::MemoryOutOfBounds, frame.store),
{
    reveal(execute_bulk_memory);
}

pub proof fn lemma_bulk_copy_overlap_examples()
    ensures copy_bytes(seq![1u8, 2u8, 3u8, 4u8], seq![1u8, 2u8, 3u8, 4u8], 1, 0, 3)
        == Some(seq![1u8, 1u8, 2u8, 3u8]),
        copy_bytes(seq![1u8, 2u8, 3u8, 4u8], seq![1u8, 2u8, 3u8, 4u8], 0, 1, 3)
        == Some(seq![2u8, 3u8, 4u8, 4u8]),
{
    let bytes = seq![1u8, 2u8, 3u8, 4u8];
    let forward = copy_bytes(bytes, bytes, 1, 0, 3).unwrap();
    let backward = copy_bytes(bytes, bytes, 0, 1, 3).unwrap();
    assert(forward[0] == 1u8 && forward[1] == 1u8 && forward[2] == 2u8 && forward[3] == 3u8);
    assert(backward[0] == 2u8 && backward[1] == 3u8 && backward[2] == 4u8 && backward[3] == 4u8);
    assert(forward =~= seq![1u8, 1u8, 2u8, 3u8]);
    assert(backward =~= seq![2u8, 3u8, 4u8, 4u8]);
}

pub proof fn lemma_bulk_zero_length(dest: Seq<u8>, source: Seq<u8>, d: nat, s: nat, value: u8)
    ensures
        copy_bytes(dest, source, d, s, 0) == if d <= dest.len() && s <= source.len() { Some(dest) } else { None },
        fill_bytes(dest, d, 0, value) == if d <= dest.len() { Some(dest) } else { None },
{
    if d <= dest.len() {
        let filled = fill_bytes(dest, d, 0, value).unwrap();
        assert(filled =~= dest);
        if s <= source.len() {
            let copied = copy_bytes(dest, source, d, s, 0).unwrap();
            assert(copied =~= dest);
        }
    }
}

pub proof fn lemma_bulk_copy_mixed_length(dst: BulkTarget, src: BulkTarget)
    ensures
        dst.address_type == ValueType::I32 || src.address_type == ValueType::I32
            ==> bulk_copy_length_type(dst, src) == ValueType::I32,
        dst.address_type == ValueType::I64 && src.address_type == ValueType::I64
            ==> bulk_copy_length_type(dst, src) == ValueType::I64,
{
}

pub proof fn lemma_bulk_effective_address_no_wrap(bytes: Seq<u8>, value: u8)
    requires bytes.len() <= 4294967296,
    ensures fill_bytes(bytes, 4294967295, 2, value) == None,
        copy_bytes(bytes, bytes, 4294967295, 0, 2) == None,
{
}

pub proof fn lemma_bulk_memory_dispatch(function: Function, frame: Frame, op: BulkMemoryOp)
    requires frame.pc < function.code.len(), function.code[frame.pc as int] == Instr::BulkMemory(op),
    ensures wasm_step(function, frame) == execute_bulk_memory(frame, op),
{
}

pub proof fn lemma_bulk_copy_wrong_length_type(frame: Frame, dst: BulkTarget, src: BulkTarget)
    requires frame.stack.len() >= 3, copy_target_types_valid(frame.store, dst, src),
        value_type(frame.stack[(frame.stack.len() - 1) as int]) != bulk_copy_length_type(dst, src),
    ensures execute_bulk_memory(frame, BulkMemoryOp::Copy(dst, src)) == Transition::Invalid,
{
    reveal(execute_bulk_memory);
}

}
