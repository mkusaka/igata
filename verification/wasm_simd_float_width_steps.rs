//! Standard SIMD promote_low/demote_zero instantiated into generic unary frame.
#[path="wasm_simd_unary_relation_projection.rs"]
pub mod wasm_simd_unary_relation_projection;
#[path="wasm_simd_float_width.rs"]
pub mod wasm_simd_float_width;
use vstd::prelude::*;
use wasm_simd_unary_relation_projection::*;
use wasm_simd_float_width::*;
use wasm_simd_float_width::wasm_simd_float_integral_whole::wasm_simd_float_integral::*;
use wasm_simd_float_width::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::*;
use wasm_simd_float_width::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub open spec fn width_projected_supported()->spec_fn(Seq<u8>)->bool{|a:Seq<u8>|true}
pub open spec fn width_projected_allowed(profile:FloatProfile,op:WidthConversion)->spec_fn(Seq<u8>,Seq<u8>)->bool{|a:Seq<u8>,out:Seq<u8>|vec_width_allowed(profile,op,a,out)}
pub open spec fn width_projected_step<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,op:WidthConversion,out:Seq<u8>)->UnaryRelationStep<S>{
    unary_relation_apply(s,width_projected_supported(),width_projected_allowed(profile,op),out)
}
pub proof fn lemma_width_projected_allowed<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,op:WidthConversion,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),vec_width_allowed(profile,op,a,out),
    ensures width_projected_step(s,profile,op,out)==UnaryRelationStep::Next(unary_relation_next(s,out)),
        ({let next=unary_relation_next(s,out);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()&&next.stack.last()==out&&forall |i:int|0<=i<s.stack.len()-1==>#[trigger] next.stack[i]==s.stack[i]}),
{lemma_unary_relation_success(s,width_projected_supported(),width_projected_allowed(profile,op),a,out);}
pub proof fn lemma_width_projected_total<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,op:WidthConversion,a:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),
    ensures width_projected_step(s,profile,op,vec_width(op,a))==UnaryRelationStep::Next(unary_relation_next(s,vec_width(op,a))),
{lemma_vec_width_total(profile,op,a);lemma_width_projected_allowed(s,profile,op,a,vec_width(op,a));}
pub proof fn lemma_width_projected_unique<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,op:WidthConversion,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),vec_width_allowed(profile,op,a,out),profile==FloatProfile::Deterministic||forall |i:nat|i<2==>!float_nan(#[trigger] float_lane(a,width_src(op),i)),
    ensures out==vec_width(op,a),width_projected_step(s,profile,op,out)==width_projected_step(s,profile,op,vec_width(op,a)),
{lemma_vec_width_unique(profile,op,a,out);}
pub proof fn lemma_width_projected_wrong_unique<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,op:WidthConversion,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),out!=vec_width(op,a),profile==FloatProfile::Deterministic||forall |i:nat|i<2==>!float_nan(#[trigger] float_lane(a,width_src(op),i)),
    ensures width_projected_step(s,profile,op,out)==UnaryRelationStep::RejectedChoice,
{
    if vec_width_allowed(profile,op,a,out){lemma_width_projected_unique(s,profile,op,a,out);assert(false);}
    lemma_unary_relation_rejected(s,width_projected_supported(),width_projected_allowed(profile,op),a,out);
}
pub proof fn lemma_width_projected_distinct<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,op:WidthConversion,a:Seq<u8>,x:Seq<u8>,y:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),x!=y,vec_width_allowed(profile,op,a,x),vec_width_allowed(profile,op,a,y),
    ensures width_projected_step(s,profile,op,x)!=width_projected_step(s,profile,op,y),
{lemma_unary_relation_distinct(s,width_projected_supported(),width_projected_allowed(profile,op),a,x,y);}
pub proof fn lemma_width_projected_invalid<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,op:WidthConversion,out:Seq<u8>)
    requires unary_relation_arg(s).is_none(),
    ensures width_projected_step(s,profile,op,out)==UnaryRelationStep::InvalidShape,
{lemma_unary_relation_invalid(s,width_projected_supported(),width_projected_allowed(profile,op),out);}
}
