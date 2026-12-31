//! False generic-store numeric SIMD projected frame/domain/choice contracts.
mod wasm_simd_float_numeric_steps;
use vstd::prelude::*;
use wasm_simd_float_numeric_steps::*;
use wasm_simd_float_numeric_steps::wasm_simd_float_relaxed_trunc::wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::*;
verus! {
proof fn incorrect_numeric_vec_step_keeps_pc<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,a:Seq<u8>,out:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),numeric_vec_supported(op,a),float_vec_valid(out),numeric_vec_allowed(op,a,out),
    ensures numeric_vec_next(s,out).pc==s.pc,
{lemma_numeric_vec_success(s,op,a,out);}
proof fn incorrect_numeric_vec_step_changes_store<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,a:Seq<u8>,out:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),numeric_vec_supported(op,a),float_vec_valid(out),numeric_vec_allowed(op,a,out),
    ensures numeric_vec_next(s,out).store!=s.store,
{lemma_numeric_vec_success(s,op,a,out);}
proof fn incorrect_numeric_vec_step_changes_locals<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,a:Seq<u8>,out:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),numeric_vec_supported(op,a),float_vec_valid(out),numeric_vec_allowed(op,a,out),
    ensures numeric_vec_next(s,out).locals!=s.locals,
{lemma_numeric_vec_success(s,op,a,out);}
proof fn incorrect_numeric_vec_step_discards_prefix<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,a:Seq<u8>,out:Seq<u8>,i:int)
    requires numeric_vec_arg(s)==Some(a),numeric_vec_supported(op,a),float_vec_valid(out),numeric_vec_allowed(op,a,out),0<=i<s.stack.len()-1,
    ensures numeric_vec_next(s,out).stack[i]!=s.stack[i],
{lemma_numeric_vec_success(s,op,a,out);}
proof fn incorrect_numeric_vec_outside_is_invalid<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,a:Seq<u8>,out:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),!numeric_vec_supported(op,a),
    ensures numeric_vec_step(s,op,out)==NumericVecTransition::InvalidShape,
{lemma_numeric_vec_outside(s,op,a,out);}
proof fn incorrect_numeric_vec_outside_is_rejected<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,a:Seq<u8>,out:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),!numeric_vec_supported(op,a),
    ensures numeric_vec_step(s,op,out)==NumericVecTransition::RejectedChoice,
{lemma_numeric_vec_outside(s,op,a,out);}
proof fn incorrect_numeric_vec_rejected_is_invalid<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,a:Seq<u8>,out:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),numeric_vec_supported(op,a),!float_vec_valid(out)||!numeric_vec_allowed(op,a,out),
    ensures numeric_vec_step(s,op,out)==NumericVecTransition::InvalidShape,
{lemma_numeric_vec_rejected(s,op,a,out);}
proof fn incorrect_numeric_vec_invalid_is_outside<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,out:Seq<u8>)
    requires numeric_vec_arg(s).is_none(),
    ensures numeric_vec_step(s,op,out)==NumericVecTransition::OutsideProvenDomain,
{lemma_numeric_vec_invalid(s,op,out);}
proof fn incorrect_numeric_vec_erases_distinct_choices<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,a:Seq<u8>,x:Seq<u8>,y:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),numeric_vec_supported(op,a),float_vec_valid(x),float_vec_valid(y),x!=y,numeric_vec_allowed(op,a,x),numeric_vec_allowed(op,a,y),
    ensures numeric_vec_step(s,op,x)==numeric_vec_step(s,op,y),
{lemma_numeric_vec_distinct(s,op,a,x,y);}
}
