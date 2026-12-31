//! Standard sqrt value relation instantiated into generic unary vector frame.
#[path="wasm_simd_unary_relation_projection.rs"]
pub mod wasm_simd_unary_relation_projection;
#[path="wasm_simd_float_sqrt_whole.rs"]
pub mod wasm_simd_float_sqrt_whole;
use vstd::prelude::*;
use wasm_simd_unary_relation_projection::*;
use wasm_simd_float_sqrt_whole::*;
use wasm_simd_float_sqrt_whole::wasm_simd_float_sqrt::*;
use wasm_simd_float_sqrt_whole::wasm_simd_float_sqrt::wasm_float_sqrt::*;
use wasm_simd_float_sqrt_whole::wasm_simd_float_sqrt::wasm_float_sqrt::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub open spec fn sqrt_projected_supported()->spec_fn(Seq<u8>)->bool{|a:Seq<u8>|true}
pub open spec fn sqrt_projected_allowed(profile:FloatProfile,fmt:FloatFormat)->spec_fn(Seq<u8>,Seq<u8>)->bool{|a:Seq<u8>,out:Seq<u8>|vec_sqrt_allowed(profile,fmt,a,out)}
pub open spec fn sqrt_projected_step<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,fmt:FloatFormat,out:Seq<u8>)->UnaryRelationStep<S>{
    unary_relation_apply(s,sqrt_projected_supported(),sqrt_projected_allowed(profile,fmt),out)
}
pub proof fn lemma_sqrt_projected_allowed<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),vec_sqrt_allowed(profile,fmt,a,out),
    ensures sqrt_projected_step(s,profile,fmt,out)==UnaryRelationStep::Next(unary_relation_next(s,out)),
        ({let next=unary_relation_next(s,out);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()&&next.stack.last()==out&&forall |i:int|0<=i<s.stack.len()-1==>#[trigger] next.stack[i]==s.stack[i]}),
{lemma_unary_relation_success(s,sqrt_projected_supported(),sqrt_projected_allowed(profile,fmt),a,out);}
pub proof fn lemma_sqrt_projected_total<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),
    ensures sqrt_projected_step(s,profile,fmt,vec_sqrt(fmt,a))==UnaryRelationStep::Next(unary_relation_next(s,vec_sqrt(fmt,a))),
{lemma_vec_sqrt_total(profile,fmt,a);lemma_sqrt_projected_allowed(s,profile,fmt,a,vec_sqrt(fmt,a));}
pub proof fn lemma_sqrt_projected_unique<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),vec_sqrt_unique_pre(profile,fmt,a,out),
    ensures out==vec_sqrt(fmt,a),sqrt_projected_step(s,profile,fmt,out)==sqrt_projected_step(s,profile,fmt,vec_sqrt(fmt,a)),
{lemma_vec_sqrt_unique_wrapped(profile,fmt,a,out);lemma_vec_sqrt_unique_post_exact(fmt,a,out);}
pub proof fn lemma_sqrt_projected_wrong_unique<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),profile==FloatProfile::Deterministic||forall |i:nat|(i+1)*float_width(fmt)<=16==>!sqrt_nan_case(#[trigger] float_lane(a,fmt,i)),out!=vec_sqrt(fmt,a),
    ensures sqrt_projected_step(s,profile,fmt,out)==UnaryRelationStep::RejectedChoice,
{
    if vec_sqrt_allowed(profile,fmt,a,out){lemma_vec_sqrt_unique_pre_exact(profile,fmt,a,out);lemma_sqrt_projected_unique(s,profile,fmt,a,out);assert(false);}
    lemma_unary_relation_rejected(s,sqrt_projected_supported(),sqrt_projected_allowed(profile,fmt),a,out);
}
pub proof fn lemma_sqrt_projected_distinct<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>,x:Seq<u8>,y:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),x!=y,vec_sqrt_allowed(profile,fmt,a,x),vec_sqrt_allowed(profile,fmt,a,y),
    ensures sqrt_projected_step(s,profile,fmt,x)!=sqrt_projected_step(s,profile,fmt,y),
{lemma_unary_relation_distinct(s,sqrt_projected_supported(),sqrt_projected_allowed(profile,fmt),a,x,y);}
pub proof fn lemma_sqrt_projected_invalid<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,fmt:FloatFormat,out:Seq<u8>)
    requires unary_relation_arg(s).is_none(),
    ensures sqrt_projected_step(s,profile,fmt,out)==UnaryRelationStep::InvalidShape,
{lemma_unary_relation_invalid(s,sqrt_projected_supported(),sqrt_projected_allowed(profile,fmt),out);}
}
