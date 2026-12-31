//! Sequential/linearization-point projection of integer atomic memory ops.
//! The separate native/shared concurrency and wait/notify TLA proofs do not
//! substitute for actual memory ordering/linearizability refinement.
#[path = "wasm_table_state.rs"]
pub mod wasm_table_state;
use vstd::prelude::*;
use wasm_table_state::*;
use wasm_table_state::wasm_indirect_calls::*;
use wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::*;
use wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub ghost struct AtomicArg {
    pub memory: nat,
    pub offset: nat,
    pub align_log2: nat,
    pub value_type: ValueType,
    pub width: nat,
}

pub ghost enum RmwOp { Add, Sub, And, Or, Xor, Exchange }
pub ghost enum AtomicMode { Load, Store, Rmw(RmwOp), CompareExchange }
pub ghost enum AtomicInstruction { Access(AtomicArg,AtomicMode), Fence }
pub ghost enum AtomicTrapKind { OutOfBounds, Unaligned }

pub ghost enum AtomicTransition {
    Next(TableFrame),
    Trap(AtomicTrapKind, TableExtendedStore),
    Invalid,
}

pub ghost struct AtomicOperands {
    pub base: nat,
    pub value: u64,       // store/RMW operand or compare-exchange expected
    pub replacement: u64, // used only for compare-exchange
}

pub open spec fn natural_atomic_align(width: nat) -> nat {
    if width==1 {0} else if width==2 {1} else if width==4 {2} else {3}
}

pub open spec fn atomic_width_valid(ty: ValueType, width: nat) -> bool {
    valid_integer_memory_width(width) && (ty==ValueType::I64 || width<=4)
}

pub open spec fn unsigned_address_limit(ty: ValueType) -> nat {
    match ty { ValueType::I32 => 4294967296, ValueType::I64 => 18446744073709551616 }
}

pub open spec fn atomic_memory_view(s: TableFrame) -> MemoryFrame {
    MemoryFrame { frame: Frame { pc: s.pc,locals:Seq::empty(),stack:Seq::empty(),store:s.store.core.core },
        data:s.store.core.data,memory_types:s.store.core.memory_types }
}

pub open spec fn atomic_arg_valid(s: TableFrame,arg: AtomicArg) -> bool {
    valid_memory(atomic_memory_view(s),arg.memory) && atomic_width_valid(arg.value_type,arg.width)
        && arg.align_log2==natural_atomic_align(arg.width)
        && arg.offset<unsigned_address_limit(s.store.core.memory_types[arg.memory as int].address_type)
}

pub open spec fn atomic_arity(mode: AtomicMode) -> nat {
    match mode { AtomicMode::Load=>1,AtomicMode::Store | AtomicMode::Rmw(_)=>2,AtomicMode::CompareExchange=>3 }
}

pub open spec fn atomic_raw(input: TableOperand, ty: ValueType) -> Option<u64> {
    match (input,ty) { (TableOperand::Num(Value::I32(v)),ValueType::I32)=>Some(v as u64),
        (TableOperand::Num(Value::I64(v)),ValueType::I64)=>Some(v),_=>None }
}

pub open spec fn decode_atomic_operands(s: TableFrame, arg: AtomicArg, mode: AtomicMode) -> Option<AtomicOperands> {
    let h=s.stack.len(); let arity=atomic_arity(mode);
    if h<arity || !atomic_arg_valid(s,arg) { None }
    else { match table_addr(s.stack[(h-arity) as int],s.store.core.memory_types[arg.memory as int].address_type) {
        Some(base)=>match mode {
            AtomicMode::Load=>Some(AtomicOperands {base,value:0,replacement:0}),
            AtomicMode::Store | AtomicMode::Rmw(_)=>match atomic_raw(s.stack.last(),arg.value_type) {
                Some(value)=>Some(AtomicOperands {base,value,replacement:0}), None=>None },
            AtomicMode::CompareExchange=>match (atomic_raw(s.stack[(h-2) as int],arg.value_type),atomic_raw(s.stack.last(),arg.value_type)) {
                (Some(value),Some(replacement))=>Some(AtomicOperands {base,value,replacement}),_=>None },
        },
        None=>None,
    } }
}

pub open spec fn atomic_word_modulus(width: nat) -> int {
    if width==1 {256} else if width==2 {65536} else if width==4 {4294967296} else {18446744073709551616}
}

pub open spec fn atomic_rmw_word(op: RmwOp,width: nat,old: u64,operand: u64) -> u64 {
    let left=low_memory_word(old,width);let right=low_memory_word(operand,width);
    match op {
        RmwOp::Add => ((left as int+right as int)%atomic_word_modulus(width)) as u64,
        RmwOp::Sub => ((left as int-right as int)%atomic_word_modulus(width)) as u64,
        RmwOp::And => low_memory_word(left & right,width),
        RmwOp::Or => low_memory_word(left | right,width),
        RmwOp::Xor => low_memory_word(left ^ right,width),
        RmwOp::Exchange => right,
    }
}

pub open spec fn atomic_compare_matches(width: nat,old: u64,expected: u64) -> bool {
    low_memory_word(old,width)==low_memory_word(expected,width)
}

pub open spec fn atomic_compare_new_word(width: nat,old: u64,expected: u64,replacement: u64) -> u64 {
    if atomic_compare_matches(width,old,expected) { low_memory_word(replacement,width) }
    else { low_memory_word(old,width) }
}

// Every narrow atomic result is zero-extended to the declared scalar type.
pub open spec fn atomic_result(ty: ValueType,width: nat,old: u64) -> TableOperand {
    match ty { ValueType::I32=>TableOperand::Num(Value::I32(low_memory_word(old,width) as u32)),
        ValueType::I64=>TableOperand::Num(Value::I64(low_memory_word(old,width))) }
}

pub open spec fn atomic_update(s: TableFrame,memory: nat,bytes: Seq<u8>,stack: Seq<TableOperand>) -> TableFrame {
    TableFrame { pc:s.pc+1,stack,store:TableExtendedStore {core:ExtendedStore {
        core:Store { memories:s.store.core.core.memories.update(memory as int,bytes), ..s.store.core.core }, ..s.store.core }, ..s.store }, ..s }
}

#[verifier::opaque]
pub open spec fn atomic_step(s: TableFrame,instruction: AtomicInstruction) -> AtomicTransition {
    match instruction {
        // Local projection only; actual SC fence effects are not represented.
        AtomicInstruction::Fence=>AtomicTransition::Next(advance_table(s,s.stack)),
        AtomicInstruction::Access(arg,mode)=>match decode_atomic_operands(s,arg,mode) {
            None=>AtomicTransition::Invalid,
            Some(inputs)=>{
                let ea=inputs.base+arg.offset;
                let bytes=s.store.core.core.memories[arg.memory as int];
                // Wasm requires both range and natural alignment checks. The
                // source trap is generic; this model labels simultaneous
                // failures by range-first priority, not a native Trap ABI.
                if ea+arg.width>bytes.len() { AtomicTransition::Trap(AtomicTrapKind::OutOfBounds,s.store) }
                else if ea%arg.width!=0 { AtomicTransition::Trap(AtomicTrapKind::Unaligned,s.store) }
                else {
                    let old=load_le_width(bytes,ea,arg.width).unwrap();
                    let prefix=s.stack.subrange(0,(s.stack.len()-atomic_arity(mode)) as int);
                    match mode {
                        AtomicMode::Load=>AtomicTransition::Next(advance_table(s,prefix.push(atomic_result(arg.value_type,arg.width,old)))),
                        AtomicMode::Store=>AtomicTransition::Next(atomic_update(s,arg.memory,
                            store_le_width(bytes,ea,arg.width,inputs.value).unwrap(),prefix)),
                        AtomicMode::Rmw(op)=>AtomicTransition::Next(atomic_update(s,arg.memory,
                            store_le_width(bytes,ea,arg.width,atomic_rmw_word(op,arg.width,old,inputs.value)).unwrap(),
                            prefix.push(atomic_result(arg.value_type,arg.width,old)))),
                        AtomicMode::CompareExchange=>{
                            let stack=prefix.push(atomic_result(arg.value_type,arg.width,old));
                            if atomic_compare_matches(arg.width,old,inputs.value) {
                                AtomicTransition::Next(atomic_update(s,arg.memory,
                                    store_le_width(bytes,ea,arg.width,atomic_compare_new_word(arg.width,old,inputs.value,inputs.replacement)).unwrap(),stack))
                            } else { AtomicTransition::Next(advance_table(s,stack)) }
                        },
                    }
                }
            },
        },
    }
}

pub proof fn lemma_masked_word_bounds(raw: u64,width: nat)
    requires valid_integer_memory_width(width),
    ensures (low_memory_word(raw,width) as int) < atomic_word_modulus(width),
        low_memory_word(low_memory_word(raw,width),width)==low_memory_word(raw,width),
        (raw as int) < atomic_word_modulus(width) ==> low_memory_word(raw,width)==raw,
{
    if width==1 {
        assert((raw & 0xffu64)<256u64 && ((raw & 0xffu64)&0xffu64)==(raw&0xffu64)
            && (raw<256u64 ==> (raw & 0xffu64)==raw)) by(bit_vector);
    } else if width==2 {
        assert((raw & 0xffffu64)<65536u64 && ((raw & 0xffffu64)&0xffffu64)==(raw&0xffffu64)
            && (raw<65536u64 ==> (raw & 0xffffu64)==raw)) by(bit_vector);
    } else if width==4 {
        assert((raw & 0xffff_ffffu64)<4294967296u64 && ((raw & 0xffff_ffffu64)&0xffff_ffffu64)==(raw&0xffff_ffffu64)
            && (raw<4294967296u64 ==> (raw & 0xffff_ffffu64)==raw)) by(bit_vector);
    }
}

pub proof fn lemma_atomic_rmw_word_range(op: RmwOp,width: nat,old: u64,operand: u64)
    requires valid_integer_memory_width(width),
    ensures (atomic_rmw_word(op,width,old,operand) as int) < atomic_word_modulus(width),
        low_memory_word(atomic_rmw_word(op,width,old,operand),width)==atomic_rmw_word(op,width,old,operand),
{
    let left=low_memory_word(old,width);let right=low_memory_word(operand,width);
    lemma_masked_word_bounds(old,width);lemma_masked_word_bounds(operand,width);
    match op {
        RmwOp::Add=>{ assert(0<atomic_word_modulus(width)<=18446744073709551616); },
        RmwOp::Sub=>{ assert(0<atomic_word_modulus(width)<=18446744073709551616); },
        RmwOp::And=>{lemma_masked_word_bounds(left&right,width);},
        RmwOp::Or=>{lemma_masked_word_bounds(left|right,width);},
        RmwOp::Xor=>{lemma_masked_word_bounds(left^right,width);},
        RmwOp::Exchange=>{},
    }
    lemma_masked_word_bounds(atomic_rmw_word(op,width,old,operand),width);
}

pub proof fn lemma_atomic_compare_word_range(width: nat,old: u64,expected: u64,replacement: u64)
    requires valid_integer_memory_width(width),
    ensures (atomic_compare_new_word(width,old,expected,replacement) as int) < atomic_word_modulus(width),
        low_memory_word(atomic_compare_new_word(width,old,expected,replacement),width)==atomic_compare_new_word(width,old,expected,replacement),
        atomic_compare_matches(width,old,expected) ==> atomic_compare_new_word(width,old,expected,replacement)==low_memory_word(replacement,width),
        !atomic_compare_matches(width,old,expected) ==> atomic_compare_new_word(width,old,expected,replacement)==low_memory_word(old,width),
{
    lemma_masked_word_bounds(old,width);lemma_masked_word_bounds(replacement,width);
}

pub proof fn lemma_atomic_write_scope(s: TableFrame,arg: AtomicArg,ea: nat,word: u64,stack: Seq<TableOperand>)
    requires atomic_arg_valid(s,arg),ea+arg.width<=s.store.core.core.memories[arg.memory as int].len(),
    ensures ({ let bytes=s.store.core.core.memories[arg.memory as int];
        let next=atomic_update(s,arg.memory,store_le_width(bytes,ea,arg.width,word).unwrap(),stack);
        let mem=next.store.core.core.memories[arg.memory as int];
        next.pc==s.pc+1 && next.locals==s.locals && next.stack==stack
        && next.store.environment==s.store.environment && next.store.core.data==s.store.core.data
        && next.store.core.memory_types==s.store.core.memory_types && next.store.core.core.globals==s.store.core.core.globals
        && next.store.core.core.memories.len()==s.store.core.core.memories.len()
        && mem.len()==bytes.len() && load_le_width(mem,ea,arg.width)==Some(low_memory_word(word,arg.width))
        && (forall |i: int| 0<=i<s.store.core.core.memories.len() && i!=arg.memory ==> #[trigger] next.store.core.core.memories[i]==s.store.core.core.memories[i])
        && (forall |i: int| 0<=i<bytes.len() && (i<ea || i>=ea+arg.width) ==> #[trigger] mem[i]==bytes[i])
    }),
{
    let bytes=s.store.core.core.memories[arg.memory as int];
    lemma_le_width_roundtrip(bytes,ea,arg.width,word);
    let written=store_le_width(bytes,ea,arg.width,word).unwrap();
    let memories=s.store.core.core.memories.update(arg.memory as int,written);
    assert(memories[arg.memory as int]==written);
    assert forall |i: int| 0<=i<memories.len() && i!=arg.memory implies #[trigger] memories[i]==s.store.core.core.memories[i] by {}
}

pub proof fn lemma_atomic_load_exact(s: TableFrame,arg: AtomicArg,inputs: AtomicOperands)
    requires decode_atomic_operands(s,arg,AtomicMode::Load)==Some(inputs),
        inputs.base+arg.offset+arg.width<=s.store.core.core.memories[arg.memory as int].len(),
        (inputs.base+arg.offset)%arg.width==0,
    ensures atomic_step(s,AtomicInstruction::Access(arg,AtomicMode::Load))==AtomicTransition::Next(advance_table(s,
        s.stack.subrange(0,(s.stack.len()-1) as int).push(atomic_result(arg.value_type,arg.width,
            load_le_width(s.store.core.core.memories[arg.memory as int],inputs.base+arg.offset,arg.width).unwrap())))),
{
    reveal(atomic_step);
}

pub proof fn lemma_atomic_store_exact(s: TableFrame,arg: AtomicArg,inputs: AtomicOperands)
    requires decode_atomic_operands(s,arg,AtomicMode::Store)==Some(inputs),
        inputs.base+arg.offset+arg.width<=s.store.core.core.memories[arg.memory as int].len(),
        (inputs.base+arg.offset)%arg.width==0,
    ensures match atomic_step(s,AtomicInstruction::Access(arg,AtomicMode::Store)) {
        AtomicTransition::Next(next)=> next.stack==s.stack.subrange(0,(s.stack.len()-2) as int)
            && load_le_width(next.store.core.core.memories[arg.memory as int],inputs.base+arg.offset,arg.width)==Some(low_memory_word(inputs.value,arg.width))
            && next.store.environment==s.store.environment && next.store.core.data==s.store.core.data
            && next.store.core.core.globals==s.store.core.core.globals && next.store.core.memory_types==s.store.core.memory_types,
        _=>false,
    },
{
    reveal(atomic_step);
    lemma_atomic_write_scope(s,arg,inputs.base+arg.offset,inputs.value,s.stack.subrange(0,(s.stack.len()-2) as int));
}

pub proof fn lemma_atomic_rmw_exact(s: TableFrame,arg: AtomicArg,inputs: AtomicOperands,op: RmwOp)
    requires decode_atomic_operands(s,arg,AtomicMode::Rmw(op))==Some(inputs),
        inputs.base+arg.offset+arg.width<=s.store.core.core.memories[arg.memory as int].len(),
        (inputs.base+arg.offset)%arg.width==0,
    ensures match atomic_step(s,AtomicInstruction::Access(arg,AtomicMode::Rmw(op))) {
        AtomicTransition::Next(next)=>{
            let ea=inputs.base+arg.offset;let bytes=s.store.core.core.memories[arg.memory as int];
            let old=load_le_width(bytes,ea,arg.width).unwrap();let new=atomic_rmw_word(op,arg.width,old,inputs.value);
            next.pc==s.pc+1 && next.locals==s.locals && next.stack==s.stack.subrange(0,(s.stack.len()-2) as int).push(atomic_result(arg.value_type,arg.width,old))
            && load_le_width(next.store.core.core.memories[arg.memory as int],ea,arg.width)==Some(new)
            && next.store.environment==s.store.environment && next.store.core.data==s.store.core.data
            && next.store.core.core.globals==s.store.core.core.globals && next.store.core.memory_types==s.store.core.memory_types
            && (forall |i: int| 0<=i<bytes.len() && (i<ea || i>=ea+arg.width) ==> #[trigger] next.store.core.core.memories[arg.memory as int][i]==bytes[i])
            && (forall |i: int| 0<=i<s.store.core.core.memories.len() && i!=arg.memory ==> #[trigger] next.store.core.core.memories[i]==s.store.core.core.memories[i])
        },_=>false,
    },
{
    reveal(atomic_step);
    let ea=inputs.base+arg.offset;let old=load_le_width(s.store.core.core.memories[arg.memory as int],ea,arg.width).unwrap();
    lemma_atomic_rmw_word_range(op,arg.width,old,inputs.value);
    lemma_atomic_write_scope(s,arg,ea,atomic_rmw_word(op,arg.width,old,inputs.value),
        s.stack.subrange(0,(s.stack.len()-2) as int).push(atomic_result(arg.value_type,arg.width,old)));
}

pub proof fn lemma_atomic_compare_exchange_exact(s: TableFrame,arg: AtomicArg,inputs: AtomicOperands)
    requires decode_atomic_operands(s,arg,AtomicMode::CompareExchange)==Some(inputs),
        inputs.base+arg.offset+arg.width<=s.store.core.core.memories[arg.memory as int].len(),
        (inputs.base+arg.offset)%arg.width==0,
    ensures match atomic_step(s,AtomicInstruction::Access(arg,AtomicMode::CompareExchange)) {
        AtomicTransition::Next(next)=>{
            let ea=inputs.base+arg.offset;let bytes=s.store.core.core.memories[arg.memory as int];
            let old=load_le_width(bytes,ea,arg.width).unwrap();
            next.pc==s.pc+1 && next.locals==s.locals && next.stack==s.stack.subrange(0,(s.stack.len()-3) as int).push(atomic_result(arg.value_type,arg.width,old))
            && (!atomic_compare_matches(arg.width,old,inputs.value) ==> next.store==s.store)
            && (atomic_compare_matches(arg.width,old,inputs.value) ==> load_le_width(next.store.core.core.memories[arg.memory as int],ea,arg.width)==Some(low_memory_word(inputs.replacement,arg.width)))
            && next.store.environment==s.store.environment && next.store.core.data==s.store.core.data
            && next.store.core.core.globals==s.store.core.core.globals && next.store.core.memory_types==s.store.core.memory_types
            && (forall |i: int| 0<=i<bytes.len() && (i<ea || i>=ea+arg.width) ==> #[trigger] next.store.core.core.memories[arg.memory as int][i]==bytes[i])
            && (forall |i: int| 0<=i<s.store.core.core.memories.len() && i!=arg.memory ==> #[trigger] next.store.core.core.memories[i]==s.store.core.core.memories[i])
        },_=>false,
    },
{
    reveal(atomic_step);
    let ea=inputs.base+arg.offset;let old=load_le_width(s.store.core.core.memories[arg.memory as int],ea,arg.width).unwrap();
    lemma_atomic_compare_word_range(arg.width,old,inputs.value,inputs.replacement);
    if atomic_compare_matches(arg.width,old,inputs.value) {
        lemma_atomic_write_scope(s,arg,ea,atomic_compare_new_word(arg.width,old,inputs.value,inputs.replacement),
            s.stack.subrange(0,(s.stack.len()-3) as int).push(atomic_result(arg.value_type,arg.width,old)));
    }
}

pub proof fn lemma_atomic_trap_preserves_store(s: TableFrame,arg: AtomicArg,inputs: AtomicOperands,mode: AtomicMode)
    requires decode_atomic_operands(s,arg,mode)==Some(inputs),
    ensures inputs.base+arg.offset+arg.width>s.store.core.core.memories[arg.memory as int].len()
        ==> atomic_step(s,AtomicInstruction::Access(arg,mode))==AtomicTransition::Trap(AtomicTrapKind::OutOfBounds,s.store),
        inputs.base+arg.offset+arg.width<=s.store.core.core.memories[arg.memory as int].len()
        && (inputs.base+arg.offset)%arg.width!=0
        ==> atomic_step(s,AtomicInstruction::Access(arg,mode))==AtomicTransition::Trap(AtomicTrapKind::Unaligned,s.store),
{
    reveal(atomic_step);
}

pub proof fn lemma_invalid_atomic_arg(s: TableFrame,arg: AtomicArg,mode: AtomicMode)
    requires !atomic_arg_valid(s,arg),
    ensures atomic_step(s,AtomicInstruction::Access(arg,mode))==AtomicTransition::Invalid,
{
    reveal(atomic_step);
}

pub proof fn lemma_invalid_atomic_operands(s: TableFrame,arg: AtomicArg,mode: AtomicMode)
    requires decode_atomic_operands(s,arg,mode)==None,
    ensures atomic_step(s,AtomicInstruction::Access(arg,mode))==AtomicTransition::Invalid,
{
    reveal(atomic_step);
}

pub proof fn lemma_atomic_effective_address_no_wrap(s: TableFrame,arg: AtomicArg,inputs: AtomicOperands,mode: AtomicMode)
    requires decode_atomic_operands(s,arg,mode)==Some(inputs),
        inputs.base+arg.offset+arg.width>unsigned_address_limit(s.store.core.memory_types[arg.memory as int].address_type),
    ensures atomic_step(s,AtomicInstruction::Access(arg,mode))==AtomicTransition::Trap(AtomicTrapKind::OutOfBounds,s.store),
{
    let view=atomic_memory_view(s);
    let decl=s.store.core.memory_types[arg.memory as int];
    let bytes=s.store.core.core.memories[arg.memory as int];
    assert(valid_memory(view,arg.memory));
    lemma_page_arithmetic(decl.page_size,bytes.len(),0);
    lemma_page_limit_representable(decl.address_type,decl.page_size,mem_page_count(view,arg.memory));
    assert(bytes.len()<=unsigned_address_limit(decl.address_type));
    lemma_atomic_trap_preserves_store(s,arg,inputs,mode);
}

// Two abstract serial, same-address fetch-add observations with invariant
// typed operands. This is a local source linearization contract, not proof
// that concurrent native execution is linearizable or that the emitter
// selects a legal batch/optimization or preserves other agents' ordering.
pub proof fn lemma_atomic_two_adds(s: TableFrame,arg: AtomicArg,inputs: AtomicOperands)
    requires decode_atomic_operands(s,arg,AtomicMode::Rmw(RmwOp::Add))==Some(inputs),
        inputs.base+arg.offset+arg.width<=s.store.core.core.memories[arg.memory as int].len(),
        (inputs.base+arg.offset)%arg.width==0,
    ensures match atomic_step(s,AtomicInstruction::Access(arg,AtomicMode::Rmw(RmwOp::Add))) {
        AtomicTransition::Next(first)=>{
            let again=TableFrame { stack:s.stack, ..first };
            match atomic_step(again,AtomicInstruction::Access(arg,AtomicMode::Rmw(RmwOp::Add))) {
                AtomicTransition::Next(second)=>{
                    let ea=inputs.base+arg.offset;let old=load_le_width(s.store.core.core.memories[arg.memory as int],ea,arg.width).unwrap();
                    let mid=atomic_rmw_word(RmwOp::Add,arg.width,old,inputs.value);
                    first.stack.last()==atomic_result(arg.value_type,arg.width,old)
                    && second.stack.last()==atomic_result(arg.value_type,arg.width,mid)
                    && load_le_width(second.store.core.core.memories[arg.memory as int],ea,arg.width)
                        ==Some(atomic_rmw_word(RmwOp::Add,arg.width,mid,inputs.value))
                    && second.store.environment==s.store.environment && second.store.core.data==s.store.core.data
                    && second.store.core.core.globals==s.store.core.core.globals && second.store.core.memory_types==s.store.core.memory_types
                },_=>false,
            }
        },_=>false,
    },
{
    reveal(atomic_step);
    let mode=AtomicMode::Rmw(RmwOp::Add);
    let ea=inputs.base+arg.offset;let bytes=s.store.core.core.memories[arg.memory as int];
    let old=load_le_width(bytes,ea,arg.width).unwrap();let mid=atomic_rmw_word(RmwOp::Add,arg.width,old,inputs.value);
    lemma_atomic_rmw_exact(s,arg,inputs,RmwOp::Add);
    lemma_atomic_write_scope(s,arg,ea,mid,s.stack.subrange(0,(s.stack.len()-2) as int).push(atomic_result(arg.value_type,arg.width,old)));
    if let AtomicTransition::Next(first)=atomic_step(s,AtomicInstruction::Access(arg,mode)) {
        let again=TableFrame { stack:s.stack, ..first };
        assert(atomic_arg_valid(again,arg));
        assert(decode_atomic_operands(again,arg,mode)==Some(inputs));
        lemma_atomic_rmw_exact(again,arg,inputs,RmwOp::Add);
    }
}

pub proof fn lemma_atomic_fence_local(s: TableFrame)
    ensures atomic_step(s,AtomicInstruction::Fence)==AtomicTransition::Next(advance_table(s,s.stack)),
{
    reveal(atomic_step);
}

pub proof fn lemma_atomic_word_examples()
    ensures atomic_rmw_word(RmwOp::Add,1,0xff,1)==0,
        atomic_rmw_word(RmwOp::Sub,2,0,1)==0xffff,
        atomic_rmw_word(RmwOp::Add,4,0xffff_ffff,1)==0,
        atomic_rmw_word(RmwOp::Add,8,u64::MAX,1)==0,
        atomic_rmw_word(RmwOp::And,1,0xaa,0x510f)==0x0a,
        atomic_rmw_word(RmwOp::Or,2,0x0080,0x10000f00)==0x0f80,
        atomic_rmw_word(RmwOp::Xor,1,0xff,0x1ff)==0,
        atomic_rmw_word(RmwOp::Exchange,2,0xaaaa,0x12345678)==0x5678,
        atomic_compare_matches(1,0x82,0xffff_ff82),
        atomic_compare_new_word(1,0x82,0xffff_ff82,0x1234)==0x34,
        atomic_compare_new_word(1,0x82,0x83,0x1234)==0x82,
        atomic_result(ValueType::I32,1,0xff)==TableOperand::Num(Value::I32(255)),
        atomic_result(ValueType::I64,4,0xffff_ffff)==TableOperand::Num(Value::I64(4294967295)),
{
    assert((0xffu64 & 0xffu64)==0xffu64 && (1u64 & 0xffu64)==1u64
        && (0u64 & 0xffffu64)==0u64 && (1u64 & 0xffffu64)==1u64
        && (0xffff_ffffu64 & 0xffff_ffffu64)==0xffff_ffffu64 && (1u64 & 0xffff_ffffu64)==1u64) by(bit_vector);
    assert((0xaau64 & 0xffu64)==0xaau64 && (0x510fu64 & 0xffu64)==0x0fu64
        && (0xaau64 & 0x0fu64)==0x0au64 && (0x0au64 & 0xffu64)==0x0au64) by(bit_vector);
    assert((0x0080u64 & 0xffffu64)==0x0080u64 && (0x10000f00u64 & 0xffffu64)==0x0f00u64
        && (0x0080u64|0x0f00u64)==0x0f80u64 && (0x0f80u64 & 0xffffu64)==0x0f80u64) by(bit_vector);
    assert((0x1ffu64 & 0xffu64)==0xffu64 && (0xffu64 ^ 0xffu64)==0u64
        && (0u64 & 0xffu64)==0u64 && (0x12345678u64 & 0xffffu64)==0x5678u64) by(bit_vector);
    assert((0x82u64&0xffu64)==0x82u64 && (0xffff_ff82u64&0xffu64)==0x82u64
        && (0x83u64&0xffu64)==0x83u64 && (0x1234u64&0xffu64)==0x34u64) by(bit_vector);
    assert((255int+1)%256==0 && (0int-1)%65536==65535
        && (4294967295int+1)%4294967296==0 && (18446744073709551615int+1)%18446744073709551616==0);
}

}
