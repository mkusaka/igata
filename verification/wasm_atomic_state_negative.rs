//! Deliberately incorrect atomic source transition and serial read/write observations.
mod wasm_atomic_semantics;
use vstd::prelude::*;
use wasm_atomic_semantics::*;
use wasm_atomic_semantics::wasm_table_state::*;
use wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::*;
use wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::*;
use wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub open spec fn sample(stack: Seq<TableOperand>) -> TableFrame {
    TableFrame { pc:0, locals:Seq::empty(), stack, store:TableExtendedStore {
        core:ExtendedStore { core:Store { memories:seq![seq![0x82u8,0xffu8,0x11u8,0x22u8],seq![0x77u8]],globals:Seq::empty() },
            data:seq![seq![3u8]], memory_types:seq![MemoryType { address_type:ValueType::I64,page_size:PageSize::OneByte,minimum:0,maximum:None },
                MemoryType { address_type:ValueType::I32,page_size:PageSize::OneByte,minimum:0,maximum:None }] },
        environment:TableEnvironment { tables:seq![seq![FuncRef::Null]],table_types:seq![TableType { index_type:ValueType::I32,minimum:0,maximum:None }],elements:Seq::empty() }
    } }
}

pub open spec fn byte_arg() -> AtomicArg { AtomicArg { memory:0,offset:0,align_log2:0,value_type:ValueType::I64,width:1 } }
pub open spec fn half_arg() -> AtomicArg { AtomicArg { memory:0,offset:0,align_log2:1,value_type:ValueType::I64,width:2 } }
pub open spec fn add_sample() -> TableFrame { sample(seq![TableOperand::Ref(FuncRef::Null),TableOperand::Num(Value::I64(1)),TableOperand::Num(Value::I64(1))]) }
pub open spec fn compare_sample(expected: u64) -> TableFrame { sample(seq![TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I64(expected)),TableOperand::Num(Value::I64(0x1234))]) }

pub proof fn lemma_sample_bytes(s: TableFrame)
    requires s.store.core.core.memories==sample(Seq::empty()).store.core.core.memories,
    ensures load_le_width(s.store.core.core.memories[0],0,1)==Some(0x82),load_le_width(s.store.core.core.memories[0],1,1)==Some(0xff),
{
    assert(((0x82u8 as u64)<<0u64)==0x82u64 && ((0xffu8 as u64)<<0u64)==0xffu64) by(bit_vector);
}

proof fn incorrect_atomic_rmw_returns_written_word_not_old()
    ensures match atomic_step(add_sample(),AtomicInstruction::Access(byte_arg(),AtomicMode::Rmw(RmwOp::Add))) {
        AtomicTransition::Next(next)=>next.stack.last()==TableOperand::Num(Value::I64(0)),_=>false,
    },
{
    let s=add_sample();let arg=byte_arg();let inputs=AtomicOperands {base:1,value:1,replacement:0};
    assert(atomic_arg_valid(s,arg));assert(decode_atomic_operands(s,arg,AtomicMode::Rmw(RmwOp::Add))==Some(inputs));
    lemma_sample_bytes(s);lemma_atomic_rmw_exact(s,arg,inputs,RmwOp::Add);lemma_masked_word_bounds(0xff,1);
}

proof fn incorrect_compare_exchange_failure_writes_memory()
    ensures match atomic_step(compare_sample(0x83),AtomicInstruction::Access(byte_arg(),AtomicMode::CompareExchange)) {
        AtomicTransition::Next(next)=>next.store!=compare_sample(0x83).store,_=>false,
    },
{
    let s=compare_sample(0x83);let arg=byte_arg();let inputs=AtomicOperands {base:0,value:0x83,replacement:0x1234};
    assert(atomic_arg_valid(s,arg));assert(decode_atomic_operands(s,arg,AtomicMode::CompareExchange)==Some(inputs));
    lemma_sample_bytes(s);lemma_atomic_compare_exchange_exact(s,arg,inputs);lemma_atomic_word_examples();
    assert((0x82u64&0xffu64)!=(0x83u64&0xffu64)) by(bit_vector);
}

proof fn incorrect_compare_exchange_matches_only_full_register()
    ensures match atomic_step(compare_sample(0xffff_ff82),AtomicInstruction::Access(byte_arg(),AtomicMode::CompareExchange)) {
        AtomicTransition::Next(next)=>next.store==compare_sample(0xffff_ff82).store,_=>false,
    },
{
    let s=compare_sample(0xffff_ff82);let arg=byte_arg();let inputs=AtomicOperands {base:0,value:0xffff_ff82,replacement:0x1234};
    assert(atomic_arg_valid(s,arg));assert(decode_atomic_operands(s,arg,AtomicMode::CompareExchange)==Some(inputs));
    lemma_sample_bytes(s);lemma_atomic_compare_exchange_exact(s,arg,inputs);lemma_atomic_word_examples();
    assert((0x1234u64 & 0xffu64)==0x34u64) by(bit_vector);
}

proof fn incorrect_unaligned_atomic_load_succeeds()
    ensures atomic_step(sample(seq![TableOperand::Num(Value::I64(1))]),AtomicInstruction::Access(half_arg(),AtomicMode::Load))
        != AtomicTransition::Trap(AtomicTrapKind::Unaligned,sample(seq![TableOperand::Num(Value::I64(1))]).store),
{
    let s=sample(seq![TableOperand::Num(Value::I64(1))]);let arg=half_arg();let inputs=AtomicOperands {base:1,value:0,replacement:0};
    assert(atomic_arg_valid(s,arg));assert(decode_atomic_operands(s,arg,AtomicMode::Load)==Some(inputs));
    lemma_atomic_trap_preserves_store(s,arg,inputs,AtomicMode::Load);
}

proof fn incorrect_atomic_alignment_immediate_is_only_hint()
    ensures atomic_step(sample(seq![TableOperand::Num(Value::I64(0))]),AtomicInstruction::Access(AtomicArg {align_log2:0,..half_arg()},AtomicMode::Load))!=AtomicTransition::Invalid,
{
    let s=sample(seq![TableOperand::Num(Value::I64(0))]);let arg=AtomicArg {align_log2:0,..half_arg()};
    assert(!atomic_arg_valid(s,arg));lemma_invalid_atomic_arg(s,arg,AtomicMode::Load);
}

proof fn incorrect_oob_atomic_store_partially_writes()
    ensures atomic_step(sample(seq![TableOperand::Num(Value::I64(4)),TableOperand::Num(Value::I64(0x1234))]),AtomicInstruction::Access(half_arg(),AtomicMode::Store))
        != AtomicTransition::Trap(AtomicTrapKind::OutOfBounds,sample(seq![TableOperand::Num(Value::I64(4)),TableOperand::Num(Value::I64(0x1234))]).store),
{
    let s=sample(seq![TableOperand::Num(Value::I64(4)),TableOperand::Num(Value::I64(0x1234))]);let arg=half_arg();let inputs=AtomicOperands {base:4,value:0x1234,replacement:0};
    assert(atomic_arg_valid(s,arg));assert(decode_atomic_operands(s,arg,AtomicMode::Store)==Some(inputs));
    lemma_atomic_trap_preserves_store(s,arg,inputs,AtomicMode::Store);
}

proof fn incorrect_mem64_atomic_address_wraps_to_zero()
    ensures atomic_step(sample(seq![TableOperand::Num(Value::I64(u64::MAX))]),AtomicInstruction::Access(AtomicArg {offset:1,..byte_arg()},AtomicMode::Load))
        != AtomicTransition::Trap(AtomicTrapKind::OutOfBounds,sample(seq![TableOperand::Num(Value::I64(u64::MAX))]).store),
{
    let s=sample(seq![TableOperand::Num(Value::I64(u64::MAX))]);let arg=AtomicArg {offset:1,..byte_arg()};let inputs=AtomicOperands {base:u64::MAX as nat,value:0,replacement:0};
    assert(atomic_arg_valid(s,arg));assert(decode_atomic_operands(s,arg,AtomicMode::Load)==Some(inputs));
    lemma_atomic_effective_address_no_wrap(s,arg,inputs,AtomicMode::Load);
}

proof fn incorrect_atomic_i64_store_accepts_i32_operand()
    ensures atomic_step(sample(seq![TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I32(7))]),AtomicInstruction::Access(byte_arg(),AtomicMode::Store))!=AtomicTransition::Invalid,
{
    let s=sample(seq![TableOperand::Num(Value::I64(0)),TableOperand::Num(Value::I32(7))]);let arg=byte_arg();
    assert(decode_atomic_operands(s,arg,AtomicMode::Store)==None);lemma_invalid_atomic_operands(s,arg,AtomicMode::Store);
}

proof fn incorrect_second_linearized_fetch_add_reads_initial_word()
    ensures match atomic_step(add_sample(),AtomicInstruction::Access(byte_arg(),AtomicMode::Rmw(RmwOp::Add))) {
        AtomicTransition::Next(first)=>match atomic_step(TableFrame {stack:add_sample().stack,..first},AtomicInstruction::Access(byte_arg(),AtomicMode::Rmw(RmwOp::Add))) {
            AtomicTransition::Next(second)=>second.stack.last()==TableOperand::Num(Value::I64(255)), _=>false,
        },_=>false,
    },
{
    let s=add_sample();let arg=byte_arg();let inputs=AtomicOperands {base:1,value:1,replacement:0};
    assert(atomic_arg_valid(s,arg));assert(decode_atomic_operands(s,arg,AtomicMode::Rmw(RmwOp::Add))==Some(inputs));
    lemma_sample_bytes(s);lemma_atomic_two_adds(s,arg,inputs);lemma_atomic_word_examples();
    assert((0u64&0xffu64)==0u64) by(bit_vector);
}

proof fn incorrect_fence_changes_local_store()
    ensures match atomic_step(sample(Seq::empty()),AtomicInstruction::Fence) {
        AtomicTransition::Next(next)=>next.store!=sample(Seq::empty()).store,_=>false,
    },
{
    lemma_atomic_fence_local(sample(Seq::empty()));
}

}
