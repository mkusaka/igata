//! False standard sqrt source projection contracts.
mod wasm_simd_float_sqrt_steps;
use vstd::prelude::*;
use wasm_simd_float_sqrt_steps::*;
use wasm_simd_float_sqrt_steps::wasm_simd_unary_relation_projection::*;
use wasm_simd_float_sqrt_steps::wasm_simd_float_sqrt_whole::*;
use wasm_simd_float_sqrt_steps::wasm_simd_float_sqrt_whole::wasm_simd_float_sqrt::*;
use wasm_simd_float_sqrt_steps::wasm_simd_float_sqrt_whole::wasm_simd_float_sqrt::wasm_float_sqrt::*;
use wasm_simd_float_sqrt_steps::wasm_simd_float_sqrt_whole::wasm_simd_float_sqrt::wasm_float_sqrt::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_sqrt_projected_total_rejected<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),
    ensures sqrt_projected_step(s,profile,fmt,vec_sqrt(fmt,a))==UnaryRelationStep::RejectedChoice,
{lemma_sqrt_projected_total(s,profile,fmt,a);}
proof fn incorrect_sqrt_projected_unique_changes_value<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),vec_sqrt_unique_pre(profile,fmt,a,out),
    ensures out!=vec_sqrt(fmt,a),
{lemma_sqrt_projected_unique(s,profile,fmt,a,out);}
proof fn incorrect_sqrt_projected_wrong_deterministic_not_rejected<S>(s:UnaryRelationFrame<S>,fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),out!=vec_sqrt(fmt,a),
    ensures sqrt_projected_step(s,FloatProfile::Deterministic,fmt,out)!=UnaryRelationStep::RejectedChoice,
{lemma_sqrt_projected_wrong_unique(s,FloatProfile::Deterministic,fmt,a,out);}
proof fn incorrect_sqrt_projected_distinct_collapses<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>,x:Seq<u8>,y:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),x!=y,vec_sqrt_allowed(profile,fmt,a,x),vec_sqrt_allowed(profile,fmt,a,y),
    ensures sqrt_projected_step(s,profile,fmt,x)==sqrt_projected_step(s,profile,fmt,y),
{lemma_sqrt_projected_distinct(s,profile,fmt,a,x,y);}
proof fn incorrect_sqrt_projected_invalid_rejected<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,fmt:FloatFormat,out:Seq<u8>)
    requires unary_relation_arg(s).is_none(),
    ensures sqrt_projected_step(s,profile,fmt,out)==UnaryRelationStep::RejectedChoice,
{lemma_sqrt_projected_invalid(s,profile,fmt,out);}
proof fn incorrect_sqrt_projected_changes_store<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),vec_sqrt_allowed(profile,fmt,a,out),
    ensures unary_relation_next(s,out).store!=s.store,
{lemma_sqrt_projected_allowed(s,profile,fmt,a,out);}
}
