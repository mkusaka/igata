//! Independent vector-only standard pmin/pmax projected source step.
#[path="wasm_simd_float_pseudo_minmax.rs"]
pub mod wasm_simd_float_pseudo_minmax;
use vstd::prelude::*;
use wasm_simd_float_pseudo_minmax::*;
use wasm_simd_float_pseudo_minmax::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_pseudo_minmax::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub open spec fn pseudo_next(s:FloatVecFrame,out:Seq<u8>)->FloatVecFrame{FloatVecFrame{pc:s.pc+1,stack:s.stack.subrange(0,(s.stack.len()-2) as int).push(out),..s}}
pub open spec fn pseudo_step(s:FloatVecFrame,fmt:FloatFormat,op:FloatMinMax,out:Seq<u8>)->FloatVecStep{
    if s.stack.len()<2{FloatVecStep::Invalid}else{
        let a=s.stack[(s.stack.len()-2) as int];let b=s.stack.last();
        if !float_vec_valid(a)||!float_vec_valid(b){FloatVecStep::Invalid}
        else if !vec_pseudo_minmax_allowed(fmt,op,a,b,out){FloatVecStep::RejectedChoice}
        else{FloatVecStep::Next(pseudo_next(s,out))}
    }
}
pub proof fn lemma_pseudo_step_success(s:FloatVecFrame,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,vec_pseudo_minmax_allowed(fmt,op,a,b,out),
    ensures pseudo_step(s,fmt,op,out)==FloatVecStep::Next(pseudo_next(s,out)),out==vec_pseudo_minmax(fmt,op,a,b),
        ({let next=pseudo_next(s,out);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()-1&&next.stack.last()==out&&forall |i:int|0<=i<s.stack.len()-2==>#[trigger] next.stack[i]==s.stack[i]}),
{
    lemma_vec_pseudo_minmax_unique(fmt,op,a,b,out);let next=pseudo_next(s,out);let prefix=s.stack.subrange(0,(s.stack.len()-2) as int);
    assert forall |i:int|0<=i<s.stack.len()-2 implies #[trigger] next.stack[i]==s.stack[i] by{assert(next.stack[i]==prefix[i]);}
}
pub proof fn lemma_pseudo_step_total(s:FloatVecFrame,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,float_vec_valid(a),float_vec_valid(b),
    ensures pseudo_step(s,fmt,op,vec_pseudo_minmax(fmt,op,a,b))==FloatVecStep::Next(pseudo_next(s,vec_pseudo_minmax(fmt,op,a,b))),
{lemma_vec_pseudo_minmax_total(fmt,op,a,b);lemma_pseudo_step_success(s,fmt,op,a,b,vec_pseudo_minmax(fmt,op,a,b));}
pub proof fn lemma_pseudo_step_reject(s:FloatVecFrame,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,float_vec_valid(a),float_vec_valid(b),!vec_pseudo_minmax_allowed(fmt,op,a,b,out),
    ensures pseudo_step(s,fmt,op,out)==FloatVecStep::RejectedChoice,
{}
pub proof fn lemma_pseudo_step_invalid(s:FloatVecFrame,fmt:FloatFormat,op:FloatMinMax,out:Seq<u8>)
    requires s.stack.len()<2||!float_vec_valid(s.stack[(s.stack.len()-2) as int])||!float_vec_valid(s.stack.last()),
    ensures pseudo_step(s,fmt,op,out)==FloatVecStep::Invalid,
{}
}
