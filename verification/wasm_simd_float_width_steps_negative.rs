//! False standard SIMD width unary relation projection contracts.
mod wasm_simd_float_width_steps;
use vstd::prelude::*;
use wasm_simd_float_width_steps::*;
use wasm_simd_float_width_steps::wasm_simd_unary_relation_projection::*;
use wasm_simd_float_width_steps::wasm_simd_float_width::*;
use wasm_simd_float_width_steps::wasm_simd_float_width::wasm_simd_float_integral_whole::wasm_simd_float_integral::*;
use wasm_simd_float_width_steps::wasm_simd_float_width::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::*;
use wasm_simd_float_width_steps::wasm_simd_float_width::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_width_projected_total_rejected<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,op:WidthConversion,a:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),
    ensures width_projected_step(s,profile,op,vec_width(op,a))==UnaryRelationStep::RejectedChoice,
{lemma_width_projected_total(s,profile,op,a);}
proof fn incorrect_width_projected_unique_changes_value<S>(s:UnaryRelationFrame<S>,op:WidthConversion,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),vec_width_allowed(FloatProfile::Deterministic,op,a,out),
    ensures out!=vec_width(op,a),
{lemma_width_projected_unique(s,FloatProfile::Deterministic,op,a,out);}
proof fn incorrect_width_projected_wrong_deterministic_not_rejected<S>(s:UnaryRelationFrame<S>,op:WidthConversion,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),out!=vec_width(op,a),
    ensures width_projected_step(s,FloatProfile::Deterministic,op,out)!=UnaryRelationStep::RejectedChoice,
{lemma_width_projected_wrong_unique(s,FloatProfile::Deterministic,op,a,out);}
proof fn incorrect_width_projected_distinct_collapses<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,op:WidthConversion,a:Seq<u8>,x:Seq<u8>,y:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),x!=y,vec_width_allowed(profile,op,a,x),vec_width_allowed(profile,op,a,y),
    ensures width_projected_step(s,profile,op,x)==width_projected_step(s,profile,op,y),
{lemma_width_projected_distinct(s,profile,op,a,x,y);}
proof fn incorrect_width_projected_invalid_rejected<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,op:WidthConversion,out:Seq<u8>)
    requires unary_relation_arg(s).is_none(),
    ensures width_projected_step(s,profile,op,out)==UnaryRelationStep::RejectedChoice,
{lemma_width_projected_invalid(s,profile,op,out);}
proof fn incorrect_width_projected_changes_store<S>(s:UnaryRelationFrame<S>,profile:FloatProfile,op:WidthConversion,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),vec_width_allowed(profile,op,a,out),
    ensures unary_relation_next(s,out).store!=s.store,
{lemma_width_projected_allowed(s,profile,op,a,out);}
}
