//! False contracts for the independently checked vector floating projection.
mod wasm_simd_float;
use vstd::prelude::*;
use wasm_simd_float::*;
use wasm_simd_float::wasm_float_arithmetic_total::*;
use wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::*;
use wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {
proof fn incorrect_arithmetic_vector_is_not_total(profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),
    ensures !vec_arithmetic_allowed(profile,fmt,op,a,b,vec_arithmetic(fmt,op,a,b)),
{lemma_vec_arithmetic_total(profile,fmt,op,a,b);}

proof fn incorrect_deterministic_arithmetic_lane_is_not_unique(fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>,i:nat)
    requires vec_arithmetic_allowed(FloatProfile::Deterministic,fmt,op,a,b,out),float_lane_valid(a,fmt,i),
    ensures float_lane(out,fmt,i)!=float_lane(vec_arithmetic(fmt,op,a,b),fmt,i),
{lemma_vec_arithmetic_lane_unique(FloatProfile::Deterministic,fmt,op,a,b,out,i);}

proof fn incorrect_abs_modifies_lane_magnitude(fmt:FloatFormat,a:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),
    ensures float_magnitude(float_lane(vec_sign(fmt,FloatVecSign::Abs,a),fmt,i))!=float_magnitude(float_lane(a,fmt,i)),
{lemma_vec_sign_lane(fmt,FloatVecSign::Abs,a,i);}

proof fn incorrect_neg_modifies_lane_magnitude(fmt:FloatFormat,a:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),
    ensures float_magnitude(float_lane(vec_sign(fmt,FloatVecSign::Neg,a),fmt,i))!=float_magnitude(float_lane(a,fmt,i)),
{lemma_vec_sign_lane(fmt,FloatVecSign::Neg,a,i);}

proof fn incorrect_equal_comparison_uses_scalar_one(fmt:FloatFormat,a:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),!float_nan(float_lane(a,fmt,i)),
    ensures load_le_width(vec_float_compare(fmt,FloatCompare::Eq,a,a),i*float_width(fmt),float_width(fmt))==Some(1u64),
{lemma_vec_float_compare_lane(fmt,FloatCompare::Eq,a,a,i);}

proof fn incorrect_nan_equal_comparison_is_true(fmt:FloatFormat,a:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),float_nan(float_lane(a,fmt,i)),
    ensures load_le_width(vec_float_compare(fmt,FloatCompare::Eq,a,a),i*float_width(fmt),float_width(fmt))!=Some(0u64),
{
    lemma_float_compare_nan(float_lane(a,fmt,i),float_lane(a,fmt,i));
    lemma_vec_float_compare_lane(fmt,FloatCompare::Eq,a,a,i);
}
proof fn incorrect_min_prefers_positive_zero()
    ensures float_lane(vec_minmax(FloatFormat::F32,FloatMinMax::Min,
        pack_float_values(FloatFormat::F32,|i:nat|signed_zero(FloatFormat::F32,false)),
        pack_float_values(FloatFormat::F32,|i:nat|signed_zero(FloatFormat::F32,true))),FloatFormat::F32,0)==signed_zero(FloatFormat::F32,false),
{
    let fmt=FloatFormat::F32;let p=pack_float_values(fmt,|i:nat|signed_zero(fmt,false));let n=pack_float_values(fmt,|i:nat|signed_zero(fmt,true));
    lemma_pack_float_value(fmt,|i:nat|signed_zero(fmt,false),0);
    lemma_pack_float_value(fmt,|i:nat|signed_zero(fmt,true),0);
    lemma_signed_zero_order(fmt);lemma_vec_minmax_lane(FloatProfile::Deterministic,fmt,FloatMinMax::Min,p,n,0);
}
proof fn incorrect_arithmetic_step_pc_is_unchanged(s:FloatVecFrame,profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,float_vec_valid(a),float_vec_valid(b),
    ensures match vec_arithmetic_step(s,profile,fmt,op,vec_arithmetic(fmt,op,a,b)){FloatVecStep::Next(t)=>t.pc==s.pc,_=>false},
{lemma_vec_arithmetic_step(s,profile,fmt,op,a,b);}
}
