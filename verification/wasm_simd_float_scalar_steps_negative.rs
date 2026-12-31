//! False mixed scalar/vector projected float lane contracts.
mod wasm_simd_float_scalar_steps;
use vstd::prelude::*;
use wasm_simd_float_scalar_steps::*;
use wasm_simd_float_scalar_steps::wasm_simd_float::*;
use wasm_simd_float_scalar_steps::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_simd_float_scalar_steps::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;
verus! {
proof fn incorrect_splat_canonicalizes_nan_payload()
    ensures float_lane(float_scalar_splat(FloatBits::F32(0x7fc01234u32)),FloatFormat::F32,1)==FloatBits::F32(0x7fc00000u32),
{lemma_float_scalar_splat(FloatBits::F32(0x7fc01234u32));}
proof fn incorrect_replace_changes_selected_bits(a:Seq<u8>,fmt:FloatFormat,i:nat,v:FloatBits)
    requires float_lane_valid(a,fmt,i),float_format(v)==fmt,
    ensures float_lane(float_scalar_replace(a,fmt,i,v).unwrap(),fmt,i)!=v,
{lemma_float_scalar_replace_exact(a,fmt,i,v);}
proof fn incorrect_replace_changes_other_lane(a:Seq<u8>,fmt:FloatFormat,i:nat,j:nat,v:FloatBits)
    requires float_lane_valid(a,fmt,i),float_lane_valid(a,fmt,j),i!=j,float_format(v)==fmt,
    ensures float_lane(float_scalar_replace(a,fmt,i,v).unwrap(),fmt,j)!=float_lane(a,fmt,j),
{lemma_float_scalar_replace_exact(a,fmt,i,v);lemma_float_scalar_replace_other_lane(a,fmt,i,j,v);}
proof fn incorrect_extract_produces_vector<S>(s:MixedFloatFrame<S>,fmt:FloatFormat,i:nat,a:Seq<u8>)
    requires s.stack.len()>0,s.stack.last()==MixedFloatValue::Vector(a),float_lane_valid(a,fmt,i),
    ensures matches!(mixed_float_output(s,MixedFloatInstruction::Extract{fmt,i}).unwrap(),MixedFloatValue::Vector(_)),
{lemma_mixed_float_extract_step(s,fmt,i,a);}
proof fn incorrect_mixed_float_changes_store<S>(s:MixedFloatFrame<S>,op:MixedFloatInstruction,out:MixedFloatValue)
    requires mixed_float_output(s,op)==Some(out),
    ensures mixed_float_next(s,op,out).store!=s.store,
{lemma_mixed_float_success(s,op,out);}
proof fn incorrect_mixed_float_discards_prefix<S>(s:MixedFloatFrame<S>,op:MixedFloatInstruction,out:MixedFloatValue,k:int)
    requires mixed_float_output(s,op)==Some(out),0<=k<s.stack.len()-mixed_float_arity(op),
    ensures mixed_float_next(s,op,out).stack[k]!=s.stack[k],
{lemma_mixed_float_success(s,op,out);}
proof fn incorrect_splat_wrong_float_format_accepted<S>(s:MixedFloatFrame<S>,fmt:FloatFormat,v:FloatBits)
    requires s.stack.len()>0,s.stack.last()==MixedFloatValue::Float(v),float_format(v)!=fmt,
    ensures mixed_float_step(s,MixedFloatInstruction::Splat{fmt})!=MixedFloatStep::Invalid,
{lemma_mixed_float_invalid(s,MixedFloatInstruction::Splat{fmt});}
proof fn incorrect_replace_integer_scalar_accepted<S>(s:MixedFloatFrame<S>,fmt:FloatFormat,i:nat,a:Seq<u8>,v:Value)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==MixedFloatValue::Vector(a),s.stack.last()==MixedFloatValue::Int(v),
    ensures mixed_float_step(s,MixedFloatInstruction::Replace{fmt,i})!=MixedFloatStep::Invalid,
{lemma_mixed_float_invalid(s,MixedFloatInstruction::Replace{fmt,i});}
proof fn incorrect_extract_invalid_lane_accepted<S>(s:MixedFloatFrame<S>,fmt:FloatFormat,i:nat,a:Seq<u8>)
    requires s.stack.len()>0,s.stack.last()==MixedFloatValue::Vector(a),float_vec_valid(a),(i+1)*float_width(fmt)>16,
    ensures mixed_float_step(s,MixedFloatInstruction::Extract{fmt,i})!=MixedFloatStep::Invalid,
{lemma_mixed_float_invalid(s,MixedFloatInstruction::Extract{fmt,i});}
}
