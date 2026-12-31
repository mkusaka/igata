//! False independent width-change projected source frame contracts.
mod wasm_simd_integer_width_steps;
use vstd::prelude::*;
use wasm_simd_integer_width_steps::*;
use wasm_simd_integer_width_steps::wasm_simd_integer_width_ops::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
verus! {
proof fn incorrect_width_step_keeps_pc(s:SimdFrame,op:WidthInstruction,out:Seq<u8>)
    requires width_instruction_output(s,op)==Some(out),
    ensures width_instruction_next(s,op,out).pc==s.pc,
{lemma_width_instruction_success(s,op,out);}
proof fn incorrect_width_step_changes_store(s:SimdFrame,op:WidthInstruction,out:Seq<u8>)
    requires width_instruction_output(s,op)==Some(out),
    ensures width_instruction_next(s,op,out).store!=s.store,
{lemma_width_instruction_success(s,op,out);}
proof fn incorrect_width_step_changes_locals(s:SimdFrame,op:WidthInstruction,out:Seq<u8>)
    requires width_instruction_output(s,op)==Some(out),
    ensures width_instruction_next(s,op,out).locals!=s.locals,
{lemma_width_instruction_success(s,op,out);}
proof fn incorrect_width_step_discards_prefix(s:SimdFrame,op:WidthInstruction,out:Seq<u8>,i:int)
    requires width_instruction_output(s,op)==Some(out),0<=i<s.stack.len()-width_instruction_arity(op),
    ensures width_instruction_next(s,op,out).stack[i]!=s.stack[i],
{lemma_width_instruction_success(s,op,out);}
proof fn incorrect_width_step_result_scalar(s:SimdFrame,op:WidthInstruction,out:Seq<u8>)
    requires width_instruction_output(s,op)==Some(out),
    ensures matches!(width_instruction_next(s,op,out).stack.last(),SimdOperand::Int(_)),
{lemma_width_instruction_success(s,op,out);}
proof fn incorrect_width_step_accepts_invalid(s:SimdFrame,op:WidthInstruction)
    requires width_instruction_output(s,op).is_none(),
    ensures width_instruction_step(s,op)!=SimdTransition::Invalid,
{lemma_width_instruction_invalid(s,op);}
}
