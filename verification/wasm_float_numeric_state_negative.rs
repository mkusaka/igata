//! Deliberately incorrect typed float-to-int source transition contracts.
mod wasm_float_numeric;
use vstd::prelude::*;
use wasm_float_numeric::*;
use wasm_float_numeric::wasm_float_bits::*;
use wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::*;
use wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::*;
use wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {
pub open spec fn sample(stack:Seq<FloatOperand>)->FloatFrame{
    FloatFrame{pc:7,locals:seq![FloatOperand::Int(Value::I64(9))],stack,
        store:TableExtendedStore{
        core:ExtendedStore{core:Store{memories:seq![seq![13u8]],globals:seq![Global{value:Value::I32(12),mutable:true}]},
            data:seq![seq![2u8]],memory_types:seq![MemoryType{address_type:ValueType::I32,page_size:PageSize::OneByte,minimum:0,maximum:None}]},
        environment:TableEnvironment{tables:seq![seq![FuncRef::Null]],table_types:seq![TableType{index_type:ValueType::I32,minimum:0,maximum:None}],elements:Seq::empty()}}}
}
pub open spec fn to32()->TruncKind{TruncKind{dest:ValueType::I32,signed:false,saturating:false}}
pub open spec fn half()->FloatBits{FloatBits::F64(0xbfe0_0000_0000_0000)}
pub open spec fn nan()->FloatBits{FloatBits::F64(0x7ff0_0000_0000_0001)}
pub proof fn lemma_half_step(s:FloatFrame)
    requires s.stack.len()>0,s.stack.last()==FloatOperand::Float(half()),
    ensures trunc_source_step(s,FloatFormat::F64,to32())==IntegerConversionStep::Next(advance_float(s,s.stack.subrange(0,(s.stack.len()-1) as int).push(FloatOperand::Int(Value::I32(0))))),
{
    lemma_negative_half_and_fraction();
    assert((0xbfe0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x3fe0_0000_0000_0000u64)by(bit_vector);
    lemma_trunc_source_step(s,FloatFormat::F64,half(),to32());
}
proof fn incorrect_float64_to_i32_retains_float()
    ensures match trunc_source_step(sample(seq![FloatOperand::Float(half())]),FloatFormat::F64,to32()){
        IntegerConversionStep::Next(next)=>next.stack.last()==FloatOperand::Float(half()),_=>false},
{lemma_half_step(sample(seq![FloatOperand::Float(half())]));}

proof fn incorrect_conversion_drops_stack_prefix()
    ensures match trunc_source_step(sample(seq![FloatOperand::Int(Value::I32(41)),FloatOperand::Float(half())]),FloatFormat::F64,to32()){
        IntegerConversionStep::Next(next)=>next.stack.len()==1,_=>false},
{lemma_half_step(sample(seq![FloatOperand::Int(Value::I32(41)),FloatOperand::Float(half())]));}

proof fn incorrect_conversion_does_not_advance_pc()
    ensures match trunc_source_step(sample(seq![FloatOperand::Float(half())]),FloatFormat::F64,to32()){
        IntegerConversionStep::Next(next)=>next.pc==7,_=>false},
{lemma_half_step(sample(seq![FloatOperand::Float(half())]));}

proof fn incorrect_conversion_clears_nonempty_memory()
    ensures match trunc_source_step(sample(seq![FloatOperand::Float(half())]),FloatFormat::F64,to32()){
        IntegerConversionStep::Next(next)=>next.store.core.core.memories.len()==0,_=>false},
{lemma_half_step(sample(seq![FloatOperand::Float(half())]));}

proof fn incorrect_nan_conversion_vanishes_trap()
    ensures trunc_source_step(sample(seq![FloatOperand::Float(nan())]),FloatFormat::F64,to32())
        !=IntegerConversionStep::Trap(IntegerConversionTrap::InvalidConversionToInteger,sample(seq![FloatOperand::Float(nan())]).store),
{
    let s=sample(seq![FloatOperand::Float(nan())]);
    assert((0x7ff0_0000_0000_0001u64&0x7fff_ffff_ffff_ffffu64)==0x7ff0_0000_0000_0001u64)by(bit_vector);
    lemma_trunc_special(nan(),to32());lemma_trunc_source_step(s,FloatFormat::F64,nan(),to32());
}
proof fn incorrect_conversion_accepts_wrong_source_width()
    ensures trunc_source_step(sample(seq![FloatOperand::Float(half())]),FloatFormat::F32,to32())!=IntegerConversionStep::Invalid,
{lemma_invalid_trunc_source(sample(seq![FloatOperand::Float(half())]),FloatFormat::F32,to32());}
}
