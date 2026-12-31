//! Incorrect typed float stack/memory/bit-preservation source claims.
mod wasm_float_bits;
use vstd::prelude::*;
use wasm_float_bits::*;
use wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::*;
use wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::*;
use wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub open spec fn sample(stack:Seq<FloatOperand>)->FloatFrame {
    FloatFrame {pc:0,locals:Seq::empty(),stack,store:TableExtendedStore {
        core:ExtendedStore {core:Store {memories:seq![seq![1u8,0u8,0x80u8,0xffu8,0u8,0u8,0xf8u8,0x7fu8]],globals:Seq::empty()},data:seq![seq![2u8]],
            memory_types:seq![MemoryType {address_type:ValueType::I64,page_size:PageSize::OneByte,minimum:0,maximum:None}]},
        environment:TableEnvironment {tables:seq![seq![FuncRef::Null]],table_types:seq![TableType {index_type:ValueType::I32,minimum:0,maximum:None}],elements:Seq::empty()}}
    }
}

pub open spec fn arg()->MemArg {MemArg {memory:0,offset:0,address_type:ValueType::I64}}

proof fn incorrect_float64_comparison_returns_i64()
    ensures match float_step(sample(seq![FloatOperand::Float(signed_zero(FloatFormat::F64,false)),FloatOperand::Float(signed_zero(FloatFormat::F64,true))]),
        FloatOp::Compare(FloatFormat::F64,FloatCompare::Eq),FloatProfile::Ordinary,None) {
        FloatTransition::Next(next)=>next.stack.last()==FloatOperand::Int(Value::I64(1)),_=>false,
    },
{
    let a=signed_zero(FloatFormat::F64,false);let b=signed_zero(FloatFormat::F64,true);let s=sample(seq![FloatOperand::Float(a),FloatOperand::Float(b)]);
    lemma_signed_zero_order(FloatFormat::F64);lemma_float_step_compare(s,FloatFormat::F64,a,b,FloatCompare::Eq);
}

proof fn incorrect_float_select_canonicalizes_chosen_nan()
    ensures match float_step(sample(seq![FloatOperand::Float(FloatBits::F32(0xff80_0001)),FloatOperand::Float(FloatBits::F32(0)),FloatOperand::Int(Value::I32(1))]),
        FloatOp::Select(FloatFormat::F32),FloatProfile::Deterministic,None) {
        FloatTransition::Next(next)=>next.stack.last()==FloatOperand::Float(FloatBits::F32(0x7fc0_0000)),_=>false,
    },
{
    let a=FloatBits::F32(0xff80_0001);let b=FloatBits::F32(0);let s=sample(seq![FloatOperand::Float(a),FloatOperand::Float(b),FloatOperand::Int(Value::I32(1))]);
    lemma_float_select(s,FloatFormat::F32,a,b,1);
}

proof fn incorrect_float_compare_accepts_mixed_formats()
    ensures float_step(sample(seq![FloatOperand::Float(FloatBits::F32(0)),FloatOperand::Float(FloatBits::F64(0))]),
        FloatOp::Compare(FloatFormat::F32,FloatCompare::Eq),FloatProfile::Ordinary,None)!=FloatTransition::Invalid,
{
    let a=FloatBits::F32(0);let b=FloatBits::F64(0);let s=sample(seq![FloatOperand::Float(a),FloatOperand::Float(b)]);
    lemma_wrong_binary_float_width(s,FloatFormat::F32,a,b,FloatCompare::Eq,FloatMinMax::Min);
}

proof fn incorrect_reinterpret_roundtrip_canonicalizes_bits()
    ensures match float_step(sample(seq![FloatOperand::Float(FloatBits::F32(0x7f80_0001))]),FloatOp::ReinterpretToInt(FloatFormat::F32),FloatProfile::Ordinary,None) {
        FloatTransition::Next(next)=>float_step(next,FloatOp::ReinterpretFromInt(FloatFormat::F32),FloatProfile::Ordinary,None)
            ==FloatTransition::Next(FloatFrame {pc:2,stack:seq![FloatOperand::Float(FloatBits::F32(0x7fc0_0000))],..sample(Seq::empty())}),_=>false,
    },
{
    let v=FloatBits::F32(0x7f80_0001);let s=sample(seq![FloatOperand::Float(v)]);lemma_float_reinterpret_step(s,v);
}

proof fn incorrect_float_memory_store_canonicalizes_nan()
    ensures match float_step(sample(seq![FloatOperand::Int(Value::I64(0)),FloatOperand::Float(FloatBits::F32(0xff80_0001))]),FloatOp::Store(FloatFormat::F32,arg()),FloatProfile::Ordinary,None) {
        FloatTransition::Next(next)=>load_le_width(next.store.core.core.memories[0],0,4)==Some(0x7fc0_0000),_=>false,
    },
{
    let v=FloatBits::F32(0xff80_0001);let s=sample(seq![FloatOperand::Int(Value::I64(0)),FloatOperand::Float(v)]);
    assert(float_memarg_valid(s,arg()));lemma_float_store(s,FloatFormat::F32,arg(),0,v);
}

proof fn incorrect_float_memory_load_changes_payload_bits()
    ensures match float_step(sample(seq![FloatOperand::Int(Value::I64(0))]),FloatOp::Load(FloatFormat::F32,arg()),FloatProfile::Ordinary,None) {
        FloatTransition::Next(next)=>next.stack.last()==FloatOperand::Float(FloatBits::F32(0x7fc0_0000)),_=>false,
    },
{
    let s=sample(seq![FloatOperand::Int(Value::I64(0))]);assert(float_memarg_valid(s,arg()));
    let bytes=s.store.core.core.memories[0];
    assert(bytes[0]==1u8&&bytes[1]==0u8&&bytes[2]==0x80u8&&bytes[3]==0xffu8);
    assert((1u64<<0u64)==1u64&&(0u64<<8u64)==0u64&&(0x80u64<<16u64)==0x0080_0000u64&&(0xffu64<<24u64)==0xff00_0000u64)by(bit_vector);
    assert(le_byte(bytes,0,0)==1u64&&le_byte(bytes,0,1)==0u64&&le_byte(bytes,0,2)==0x0080_0000u64&&le_byte(bytes,0,3)==0xff00_0000u64);
    assert((1u64|0u64|0x0080_0000u64|0xff00_0000u64)==0xff80_0001u64)by(bit_vector);
    assert(load_le_width(bytes,0,4)==Some(0xff80_0001));
    lemma_float_load(s,FloatFormat::F32,arg(),0);
}

proof fn incorrect_float_oob_store_does_not_trap()
    ensures float_step(sample(seq![FloatOperand::Int(Value::I64(6)),FloatOperand::Float(FloatBits::F32(0))]),FloatOp::Store(FloatFormat::F32,arg()),FloatProfile::Ordinary,None)
        !=FloatTransition::Trap(TrapKind::MemoryOutOfBounds,sample(seq![FloatOperand::Int(Value::I64(6)),FloatOperand::Float(FloatBits::F32(0))]).store),
{
    let v=FloatBits::F32(0);let s=sample(seq![FloatOperand::Int(Value::I64(6)),FloatOperand::Float(v)]);
    assert(float_memarg_valid(s,arg()));lemma_float_store(s,FloatFormat::F32,arg(),6,v);
}

proof fn incorrect_float_store_reload_loses_negative_zero()
    ensures match float_step(sample(seq![FloatOperand::Int(Value::I64(0)),FloatOperand::Float(FloatBits::F64(0x8000_0000_0000_0000))]),FloatOp::Store(FloatFormat::F64,arg()),FloatProfile::Ordinary,None) {
        FloatTransition::Next(written)=>{
            let reload=FloatFrame {stack:written.stack.push(FloatOperand::Int(Value::I64(0))),..written};
            float_step(reload,FloatOp::Load(FloatFormat::F64,arg()),FloatProfile::Ordinary,None)
                ==FloatTransition::Next(FloatFrame {pc:2,stack:seq![FloatOperand::Float(FloatBits::F64(0))],..written})
        },_=>false,
    },
{
    let v=FloatBits::F64(0x8000_0000_0000_0000);let s=sample(seq![FloatOperand::Int(Value::I64(0)),FloatOperand::Float(v)]);
    assert(float_memarg_valid(s,arg()));lemma_float_store_load_roundtrip(s,FloatFormat::F64,arg(),0,v);
}

}
