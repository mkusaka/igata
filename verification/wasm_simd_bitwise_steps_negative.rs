//! False typed projected bitwise operation contracts.
mod wasm_simd_bitwise_steps;
use vstd::prelude::*;
use wasm_simd_bitwise_steps::*;
use wasm_simd_bitwise_steps::wasm_simd_bitwise::*;
use wasm_simd_bitwise_steps::wasm_simd_bitwise::wasm_simd_bytes::*;
verus! {
proof fn incorrect_bitwise_step_keeps_pc(s:SimdFrame,op:BitwiseInstruction,out:Seq<u8>)
    requires bitwise_step_output(s,op)==Some(out),
    ensures bitwise_next(s,op,out).pc==s.pc,
{lemma_bitwise_success(s,op,out);}
proof fn incorrect_bitwise_step_changes_store(s:SimdFrame,op:BitwiseInstruction,out:Seq<u8>)
    requires bitwise_step_output(s,op)==Some(out),
    ensures bitwise_next(s,op,out).store!=s.store,
{lemma_bitwise_success(s,op,out);}
proof fn incorrect_bitwise_step_changes_locals(s:SimdFrame,op:BitwiseInstruction,out:Seq<u8>)
    requires bitwise_step_output(s,op)==Some(out),
    ensures bitwise_next(s,op,out).locals!=s.locals,
{lemma_bitwise_success(s,op,out);}
proof fn incorrect_bitwise_step_discards_prefix(s:SimdFrame,op:BitwiseInstruction,out:Seq<u8>,i:int)
    requires bitwise_step_output(s,op)==Some(out),0<=i<s.stack.len()-bitwise_arity(op),
    ensures bitwise_next(s,op,out).stack[i]!=s.stack[i],
{lemma_bitwise_success(s,op,out);}
proof fn incorrect_bitwise_step_scalar_result(s:SimdFrame,op:BitwiseInstruction,out:Seq<u8>)
    requires bitwise_step_output(s,op)==Some(out),
    ensures matches!(bitwise_next(s,op,out).stack.last(),SimdOperand::Int(_)),
{lemma_bitwise_success(s,op,out);}
proof fn incorrect_bitwise_step_bad_operands_accepted(s:SimdFrame,op:BitwiseInstruction)
    requires bitwise_step_output(s,op).is_none(),
    ensures bitwise_step(s,op)!=SimdTransition::Invalid,
{lemma_bitwise_invalid(s,op);}
}
