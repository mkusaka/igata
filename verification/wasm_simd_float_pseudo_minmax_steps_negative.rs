//! False independent pseudo-minmax projected source contracts.
mod wasm_simd_float_pseudo_minmax_steps;
use vstd::prelude::*;
use wasm_simd_float_pseudo_minmax_steps::*;
use wasm_simd_float_pseudo_minmax_steps::wasm_simd_float_pseudo_minmax::*;
use wasm_simd_float_pseudo_minmax_steps::wasm_simd_float_pseudo_minmax::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_pseudo_minmax_steps::wasm_simd_float_pseudo_minmax::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_pseudo_step_keeps_pc(s:FloatVecFrame,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,vec_pseudo_minmax_allowed(fmt,op,a,b,out),
    ensures pseudo_next(s,out).pc==s.pc,
{lemma_pseudo_step_success(s,fmt,op,a,b,out);}
proof fn incorrect_pseudo_step_changes_store(s:FloatVecFrame,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,vec_pseudo_minmax_allowed(fmt,op,a,b,out),
    ensures pseudo_next(s,out).store!=s.store,
{lemma_pseudo_step_success(s,fmt,op,a,b,out);}
proof fn incorrect_pseudo_step_changes_locals(s:FloatVecFrame,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,vec_pseudo_minmax_allowed(fmt,op,a,b,out),
    ensures pseudo_next(s,out).locals!=s.locals,
{lemma_pseudo_step_success(s,fmt,op,a,b,out);}
proof fn incorrect_pseudo_step_discards_prefix(s:FloatVecFrame,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>,i:int)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,vec_pseudo_minmax_allowed(fmt,op,a,b,out),0<=i<s.stack.len()-2,
    ensures pseudo_next(s,out).stack[i]!=s.stack[i],
{lemma_pseudo_step_success(s,fmt,op,a,b,out);}
proof fn incorrect_pseudo_step_allows_other_output(s:FloatVecFrame,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,vec_pseudo_minmax_allowed(fmt,op,a,b,out),
    ensures out!=vec_pseudo_minmax(fmt,op,a,b),
{lemma_pseudo_step_success(s,fmt,op,a,b,out);}
proof fn incorrect_pseudo_step_rejected_is_invalid(s:FloatVecFrame,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,float_vec_valid(a),float_vec_valid(b),!vec_pseudo_minmax_allowed(fmt,op,a,b,out),
    ensures pseudo_step(s,fmt,op,out)==FloatVecStep::Invalid,
{lemma_pseudo_step_reject(s,fmt,op,a,b,out);}
proof fn incorrect_pseudo_step_invalid_is_rejected(s:FloatVecFrame,fmt:FloatFormat,op:FloatMinMax,out:Seq<u8>)
    requires s.stack.len()<2,
    ensures pseudo_step(s,fmt,op,out)==FloatVecStep::RejectedChoice,
{lemma_pseudo_step_invalid(s,fmt,op,out);}
}
