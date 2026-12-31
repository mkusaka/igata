//! False independent select/const/splat projected source contracts.
mod wasm_simd_select_steps;
use vstd::prelude::*;
use wasm_simd_select_steps::*;
use wasm_simd_select_steps::wasm_simd_relaxed_select::wasm_simd_bytes::*;
verus! {
proof fn incorrect_select_step_keeps_pc(s:SimdFrame,op:SelectInstruction,out:Seq<u8>)
    requires select_output(s,op)==Some(out),
    ensures select_next(s,op,out).pc==s.pc,
{lemma_select_success(s,op,out);}
proof fn incorrect_select_step_changes_store(s:SimdFrame,op:SelectInstruction,out:Seq<u8>)
    requires select_output(s,op)==Some(out),
    ensures select_next(s,op,out).store!=s.store,
{lemma_select_success(s,op,out);}
proof fn incorrect_select_step_changes_locals(s:SimdFrame,op:SelectInstruction,out:Seq<u8>)
    requires select_output(s,op)==Some(out),
    ensures select_next(s,op,out).locals!=s.locals,
{lemma_select_success(s,op,out);}
proof fn incorrect_select_step_discards_prefix(s:SimdFrame,op:SelectInstruction,out:Seq<u8>,i:int)
    requires select_output(s,op)==Some(out),0<=i<s.stack.len()-select_arity(op),
    ensures select_next(s,op,out).stack[i]!=s.stack[i],
{lemma_select_success(s,op,out);}
proof fn incorrect_select_step_produces_scalar(s:SimdFrame,op:SelectInstruction,out:Seq<u8>)
    requires select_output(s,op)==Some(out),
    ensures matches!(select_next(s,op,out).stack.last(),SimdOperand::Int(_)),
{lemma_select_success(s,op,out);}
proof fn incorrect_select_step_invalid_accepted(s:SimdFrame,op:SelectInstruction)
    requires select_output(s,op).is_none(),
    ensures select_step(s,op)!=SimdTransition::Invalid,
{lemma_select_invalid(s,op);}
proof fn incorrect_const_step_pops_existing(s:SimdFrame,v:Seq<u8>)
    requires vector_valid(v),
    ensures select_next(s,SelectInstruction::Const(v),v).stack.len()!=s.stack.len()+1,
{lemma_select_const_step(s,v);lemma_select_success(s,SelectInstruction::Const(v),v);}
}
