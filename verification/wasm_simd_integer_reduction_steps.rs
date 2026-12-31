//! Independent typed vector-to-i32 reduction step projection.
#[path="wasm_simd_integer_reductions.rs"]
pub mod wasm_simd_integer_reductions;
use vstd::prelude::*;
use wasm_simd_integer_reductions::*;
use wasm_simd_integer_reductions::wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_integer_reductions::wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub ghost enum StdReduction{AnyTrue,AllTrue(nat),Bitmask(nat)}
pub open spec fn std_reduction_valid(op:StdReduction)->bool{
    match op{StdReduction::AnyTrue=>true,StdReduction::AllTrue(w)|StdReduction::Bitmask(w)=>valid_integer_memory_width(w)}
}
pub open spec fn std_reduction_value(op:StdReduction,v:Seq<u8>)->Option<u32>{
    match op{StdReduction::AnyTrue=>std_any_true(v),StdReduction::AllTrue(w)=>std_all_true(w,v),StdReduction::Bitmask(w)=>std_bitmask(w,v)}
}
pub open spec fn std_reduction_step(op:StdReduction,s:SimdFrame)->SimdTransition{
    if s.stack.len()==0||!std_reduction_valid(op){SimdTransition::Invalid}else{match s.stack.last(){
        SimdOperand::Vector(v)=>match std_reduction_value(op,v){None=>SimdTransition::Invalid,Some(x)=>SimdTransition::Next(simd_advance(s,s.stack.subrange(0,(s.stack.len()-1) as int).push(SimdOperand::Int(Value::I32(x)))))},
        _=>SimdTransition::Invalid,
    }}
}
pub proof fn lemma_reduction_value_total(op:StdReduction,v:Seq<u8>)
    requires std_reduction_valid(op),vector_valid(v),
    ensures std_reduction_value(op,v).is_some(),
{
    match op{StdReduction::AnyTrue=>{lemma_std_any_true(v);},StdReduction::AllTrue(w)=>{lemma_std_all_true(w,v);},StdReduction::Bitmask(w)=>{lemma_std_bitmask_all_bits(w,v);}}
}
pub proof fn lemma_std_reduction_step(op:StdReduction,s:SimdFrame,v:Seq<u8>)
    requires std_reduction_valid(op),s.stack.len()>0,s.stack.last()==SimdOperand::Vector(v),vector_valid(v),
    ensures ({let x=std_reduction_value(op,v).unwrap();let next=simd_advance(s,s.stack.subrange(0,(s.stack.len()-1) as int).push(SimdOperand::Int(Value::I32(x))));
        std_reduction_step(op,s)==SimdTransition::Next(next)&&next.pc==s.pc+1&&next.store==s.store&&next.locals==s.locals&&next.stack.len()==s.stack.len()&&
        next.stack.last()==SimdOperand::Int(Value::I32(x))&&forall |i:int|0<=i<s.stack.len()-1==>#[trigger] next.stack[i]==s.stack[i]}),
{
    lemma_reduction_value_total(op,v);let prefix=s.stack.subrange(0,(s.stack.len()-1) as int);
    let next=simd_advance(s,prefix.push(SimdOperand::Int(Value::I32(std_reduction_value(op,v).unwrap()))));
    assert forall |i:int|0<=i<s.stack.len()-1 implies #[trigger] next.stack[i]==s.stack[i] by{assert(next.stack[i]==prefix[i]);}
}
pub proof fn lemma_std_reduction_invalid(op:StdReduction,s:SimdFrame)
    requires s.stack.len()==0||!std_reduction_valid(op)||match s.stack.last(){SimdOperand::Vector(v)=>!vector_valid(v),_=>true},
    ensures std_reduction_step(op,s)==SimdTransition::Invalid,
{}
}
