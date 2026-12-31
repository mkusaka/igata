//! Incorrect typed SIMD extract/replace projected state contracts.
mod wasm_simd_bytes;
use vstd::prelude::*;
use wasm_simd_bytes::*;
use wasm_simd_bytes::wasm_semantics::*;
verus! {
pub open spec fn sample()->Seq<u8>{Seq::new(16,|i:int|i as u8)}
pub open spec fn frame(stack:Seq<SimdOperand>)->SimdFrame{
    SimdFrame{pc:3,locals:seq![SimdOperand::Int(Value::I32(5))],stack,
        store:Store{memories:seq![seq![1u8,2u8]],globals:seq![Global{value:Value::I32(9),mutable:true}]}}
}
proof fn incorrect_i64_extract_returns_i32()
    ensures match simd_extract_step(frame(seq![SimdOperand::Vector(sample())]),8,0,false){
        SimdTransition::Next(next)=>match next.stack.last(){SimdOperand::Int(v)=>value_type(v)==ValueType::I32,_=>false},_=>false},
{lemma_extract_step(frame(seq![SimdOperand::Vector(sample())]),sample(),8,0,false);}
proof fn incorrect_extract_does_not_advance_pc()
    ensures match simd_extract_step(frame(seq![SimdOperand::Vector(sample())]),1,0,true){
        SimdTransition::Next(next)=>next.pc==3,_=>false},
{lemma_extract_step(frame(seq![SimdOperand::Vector(sample())]),sample(),1,0,true);}
proof fn incorrect_replace_accepts_wrong_input_width()
    ensures simd_replace_step(frame(seq![SimdOperand::Vector(sample()),SimdOperand::Int(Value::I64(7))]),1,0)!=SimdTransition::Invalid,
{reveal(simd_replace_step);}
proof fn incorrect_signed_extract_admitted_for_i32_lane()
    ensures simd_extract_step(frame(seq![SimdOperand::Vector(sample())]),4,0,true)!=SimdTransition::Invalid,
{reveal(simd_extract_step);}
proof fn incorrect_replace_changes_unrelated_memory()
    ensures match simd_replace_step(frame(seq![SimdOperand::Vector(sample()),SimdOperand::Int(Value::I32(255))]),1,0){
        SimdTransition::Next(next)=>next.store.memories[0][0]==255u8,_=>false},
{
    let s=frame(seq![SimdOperand::Vector(sample()),SimdOperand::Int(Value::I32(255))]);
    lemma_replace_step(s,sample(),Value::I32(255),1,0);
}
}
