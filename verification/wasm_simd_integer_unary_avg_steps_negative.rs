//! False independent integer SIMD unary/avg projected source contracts.
mod wasm_simd_integer_unary_avg_steps;
use vstd::prelude::*;
use wasm_simd_integer_unary_avg_steps::*;
use wasm_simd_integer_unary_avg_steps::wasm_simd_integer_unary_avg::wasm_simd_integer::wasm_simd_bytes::*;
verus! {
proof fn incorrect_unary_avg_step_keeps_pc(s:SimdFrame,op:UnaryAvgInstruction,out:Seq<u8>)
    requires unary_avg_output(s,op)==Some(out),
    ensures unary_avg_next(s,op,out).pc==s.pc,
{lemma_unary_avg_success(s,op,out);}
proof fn incorrect_unary_avg_step_changes_store(s:SimdFrame,op:UnaryAvgInstruction,out:Seq<u8>)
    requires unary_avg_output(s,op)==Some(out),
    ensures unary_avg_next(s,op,out).store!=s.store,
{lemma_unary_avg_success(s,op,out);}
proof fn incorrect_unary_avg_step_changes_locals(s:SimdFrame,op:UnaryAvgInstruction,out:Seq<u8>)
    requires unary_avg_output(s,op)==Some(out),
    ensures unary_avg_next(s,op,out).locals!=s.locals,
{lemma_unary_avg_success(s,op,out);}
proof fn incorrect_unary_avg_step_discards_prefix(s:SimdFrame,op:UnaryAvgInstruction,out:Seq<u8>,i:int)
    requires unary_avg_output(s,op)==Some(out),0<=i<s.stack.len()-unary_avg_arity(op),
    ensures unary_avg_next(s,op,out).stack[i]!=s.stack[i],
{lemma_unary_avg_success(s,op,out);}
proof fn incorrect_unary_avg_step_result_scalar(s:SimdFrame,op:UnaryAvgInstruction,out:Seq<u8>)
    requires unary_avg_output(s,op)==Some(out),
    ensures matches!(unary_avg_next(s,op,out).stack.last(),SimdOperand::Int(_)),
{lemma_unary_avg_success(s,op,out);}
proof fn incorrect_unary_avg_step_accepts_invalid(s:SimdFrame,op:UnaryAvgInstruction)
    requires unary_avg_output(s,op).is_none(),
    ensures unary_avg_step(s,op)!=SimdTransition::Invalid,
{lemma_unary_avg_invalid(s,op);}
}
