//! False mixed scalar-vector source relation/composition contracts.
mod wasm_simd_mixed_relation_steps;
use vstd::prelude::*;
use wasm_simd_mixed_relation_steps::*;
use wasm_simd_mixed_relation_steps::wasm_simd_float_scalar_steps::*;
use wasm_simd_mixed_relation_steps::wasm_simd_float_scalar_steps::wasm_simd_float::*;
use wasm_simd_mixed_relation_steps::wasm_simd_float_scalar_steps::wasm_simd_float::wasm_float_arithmetic_total::*;
use wasm_simd_mixed_relation_steps::wasm_simd_float_scalar_steps::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_mixed_relation_keeps_pc<S>(s:MixedFloatFrame<S>,n:nat,p:spec_fn(Seq<Seq<u8>>)->bool,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,args:Seq<Seq<u8>>,out:Seq<u8>)
    requires mixed_relation_args(s,n)==Some(args),p(args),float_vec_valid(out),r(args,out),
    ensures mixed_relation_next(s,n,out).pc==s.pc,
{lemma_mixed_relation_success(s,n,p,r,args,out);}
proof fn incorrect_mixed_relation_changes_store<S>(s:MixedFloatFrame<S>,n:nat,p:spec_fn(Seq<Seq<u8>>)->bool,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,args:Seq<Seq<u8>>,out:Seq<u8>)
    requires mixed_relation_args(s,n)==Some(args),p(args),float_vec_valid(out),r(args,out),
    ensures mixed_relation_next(s,n,out).store!=s.store,
{lemma_mixed_relation_success(s,n,p,r,args,out);}
proof fn incorrect_mixed_relation_changes_scalar_prefix<S>(s:MixedFloatFrame<S>,n:nat,p:spec_fn(Seq<Seq<u8>>)->bool,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,args:Seq<Seq<u8>>,out:Seq<u8>,k:int,v:FloatBits)
    requires mixed_relation_args(s,n)==Some(args),p(args),float_vec_valid(out),r(args,out),0<=k<s.stack.len()-n,s.stack[k]==MixedFloatValue::Float(v),
    ensures mixed_relation_next(s,n,out).stack[k]!=MixedFloatValue::Float(v),
{lemma_mixed_relation_success(s,n,p,r,args,out);}
proof fn incorrect_mixed_relation_invalid_is_rejected<S>(s:MixedFloatFrame<S>,n:nat,p:spec_fn(Seq<Seq<u8>>)->bool,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires mixed_relation_args(s,n).is_none(),
    ensures mixed_relation_apply(s,n,p,r,out)==MixedRelationStep::RejectedChoice,
{lemma_mixed_relation_invalid(s,n,p,r,out);}
proof fn incorrect_mixed_relation_outside_is_invalid<S>(s:MixedFloatFrame<S>,n:nat,p:spec_fn(Seq<Seq<u8>>)->bool,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,args:Seq<Seq<u8>>,out:Seq<u8>)
    requires mixed_relation_args(s,n)==Some(args),!p(args),
    ensures mixed_relation_apply(s,n,p,r,out)==MixedRelationStep::InvalidShape,
{lemma_mixed_relation_outside(s,n,p,r,args,out);}
proof fn incorrect_mixed_relation_rejected_is_outside<S>(s:MixedFloatFrame<S>,n:nat,p:spec_fn(Seq<Seq<u8>>)->bool,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,args:Seq<Seq<u8>>,out:Seq<u8>)
    requires mixed_relation_args(s,n)==Some(args),p(args),!float_vec_valid(out)||!r(args,out),
    ensures mixed_relation_apply(s,n,p,r,out)==MixedRelationStep::OutsideProvenDomain,
{lemma_mixed_relation_rejected(s,n,p,r,args,out);}
proof fn incorrect_mixed_relation_distinct_collapses<S>(s:MixedFloatFrame<S>,n:nat,p:spec_fn(Seq<Seq<u8>>)->bool,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,args:Seq<Seq<u8>>,x:Seq<u8>,y:Seq<u8>)
    requires mixed_relation_args(s,n)==Some(args),p(args),float_vec_valid(x),float_vec_valid(y),x!=y,r(args,x),r(args,y),
    ensures mixed_relation_apply(s,n,p,r,x)==mixed_relation_apply(s,n,p,r,y),
{lemma_mixed_relation_distinct(s,n,p,r,args,x,y);}
proof fn incorrect_splat_arithmetic_advances_only_one<S>(s:MixedFloatFrame<S>,profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,v:FloatBits)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==MixedFloatValue::Vector(a),s.stack.last()==MixedFloatValue::Float(v),float_vec_valid(a),float_format(v)==fmt,
    ensures mixed_relation_next(mixed_float_next(s,MixedFloatInstruction::Splat{fmt},MixedFloatValue::Vector(float_scalar_splat(v))),2,vec_arithmetic(fmt,op,a,float_scalar_splat(v))).pc==s.pc+1,
{lemma_mixed_splat_arithmetic_composition(s,profile,fmt,op,a,v);}
proof fn incorrect_splat_arithmetic_drops_result<S>(s:MixedFloatFrame<S>,profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,v:FloatBits)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==MixedFloatValue::Vector(a),s.stack.last()==MixedFloatValue::Float(v),float_vec_valid(a),float_format(v)==fmt,
    ensures mixed_relation_next(mixed_float_next(s,MixedFloatInstruction::Splat{fmt},MixedFloatValue::Vector(float_scalar_splat(v))),2,vec_arithmetic(fmt,op,a,float_scalar_splat(v))).stack.len()==s.stack.len()-2,
{lemma_mixed_splat_arithmetic_composition(s,profile,fmt,op,a,v);}
}
