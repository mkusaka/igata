//! False typed vector-to-i32 projected reduction step contracts.
mod wasm_simd_integer_reduction_steps;
use vstd::prelude::*;
use wasm_simd_integer_reduction_steps::*;
use wasm_simd_integer_reduction_steps::wasm_simd_integer_reductions::wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_integer_reduction_steps::wasm_simd_integer_reductions::wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
proof fn incorrect_reduction_step_keeps_pc(op:StdReduction,s:SimdFrame,v:Seq<u8>)
    requires std_reduction_valid(op),s.stack.len()>0,s.stack.last()==SimdOperand::Vector(v),vector_valid(v),
    ensures match std_reduction_step(op,s){SimdTransition::Next(next)=>next.pc==s.pc,_=>false},
{lemma_std_reduction_step(op,s,v);}
proof fn incorrect_reduction_step_changes_store(op:StdReduction,s:SimdFrame,v:Seq<u8>)
    requires std_reduction_valid(op),s.stack.len()>0,s.stack.last()==SimdOperand::Vector(v),vector_valid(v),
    ensures match std_reduction_step(op,s){SimdTransition::Next(next)=>next.store!=s.store,_=>false},
{lemma_std_reduction_step(op,s,v);}
proof fn incorrect_reduction_step_discards_prefix(op:StdReduction,s:SimdFrame,v:Seq<u8>,i:int)
    requires std_reduction_valid(op),s.stack.len()>0,s.stack.last()==SimdOperand::Vector(v),vector_valid(v),0<=i<s.stack.len()-1,
    ensures match std_reduction_step(op,s){SimdTransition::Next(next)=>next.stack[i]!=s.stack[i],_=>false},
{lemma_std_reduction_step(op,s,v);}
proof fn incorrect_reduction_step_produces_vector(op:StdReduction,s:SimdFrame,v:Seq<u8>)
    requires std_reduction_valid(op),s.stack.len()>0,s.stack.last()==SimdOperand::Vector(v),vector_valid(v),
    ensures match std_reduction_step(op,s){SimdTransition::Next(next)=>matches!(next.stack.last(),SimdOperand::Vector(_)),_=>false},
{lemma_std_reduction_step(op,s,v);}
proof fn incorrect_reduction_step_produces_i64(op:StdReduction,s:SimdFrame,v:Seq<u8>)
    requires std_reduction_valid(op),s.stack.len()>0,s.stack.last()==SimdOperand::Vector(v),vector_valid(v),
    ensures match std_reduction_step(op,s){SimdTransition::Next(next)=>matches!(next.stack.last(),SimdOperand::Int(Value::I64(_))),_=>false},
{lemma_std_reduction_step(op,s,v);}
proof fn incorrect_reduction_step_accepts_invalid(op:StdReduction,s:SimdFrame)
    requires s.stack.len()==0||!std_reduction_valid(op)||match s.stack.last(){SimdOperand::Vector(v)=>!vector_valid(v),_=>true},
    ensures std_reduction_step(op,s)!=SimdTransition::Invalid,
{lemma_std_reduction_invalid(op,s);}
}
