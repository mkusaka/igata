mod wasm_simd_float_misc_whole;
use vstd::prelude::*;
use wasm_simd_float_misc_whole::*;
use wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;
verus! {
proof fn incorrect_vec_sign_can_differ(fmt:FloatFormat,op:FloatVecSign,a:Seq<u8>,out:Seq<u8>)
    requires vec_sign_allowed(fmt,op,a,out),
    ensures out!=vec_sign(fmt,op,a),
{lemma_vec_sign_unique(fmt,op,a,out);}
proof fn incorrect_vec_abs_twice_changes_bits(fmt:FloatFormat,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures vec_sign(fmt,FloatVecSign::Abs,vec_sign(fmt,FloatVecSign::Abs,a))!=vec_sign(fmt,FloatVecSign::Abs,a),
{lemma_vec_abs_idempotent(fmt,a);}
proof fn incorrect_vec_compare_can_differ(fmt:FloatFormat,op:FloatCompare,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires vec_float_compare_allowed(fmt,op,a,b,out),
    ensures out!=vec_float_compare(fmt,op,a,b),
{lemma_vec_float_compare_unique(fmt,op,a,b,out);}
proof fn incorrect_nan_compare_ne_false(fmt:FloatFormat,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),float_lane_valid(b,fmt,i),float_nan(float_lane(a,fmt,i))||float_nan(float_lane(b,fmt,i)),
    ensures load_le_width(vec_float_compare(fmt,FloatCompare::Ne,a,b),i*float_width(fmt),float_width(fmt))==Some(0u64),
{lemma_vec_float_compare_nan_lane(fmt,FloatCompare::Ne,a,b,i);}
proof fn incorrect_deterministic_minmax_vec_differs(fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires vec_minmax_allowed(FloatProfile::Deterministic,fmt,op,a,b,out),
    ensures out!=vec_minmax(fmt,op,a,b),
{lemma_vec_minmax_unique(FloatProfile::Deterministic,fmt,op,a,b,out);}
proof fn incorrect_non_nan_minmax_vec_differs(fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires vec_minmax_allowed(FloatProfile::Ordinary,fmt,op,a,b,out),
        forall |i:nat|(i+1)*float_width(fmt)<=16==>!float_nan(#[trigger] float_lane(a,fmt,i))&&!float_nan(float_lane(b,fmt,i)),
    ensures out!=vec_minmax(fmt,op,a,b),
{lemma_vec_minmax_unique(FloatProfile::Ordinary,fmt,op,a,b,out);}
proof fn incorrect_opposite_zero_minmax_sign(profile:FloatProfile,fmt:FloatFormat)
    ensures vec_minmax(fmt,FloatMinMax::Min,vec_zero(fmt,false),vec_zero(fmt,true))!=vec_zero(fmt,true)||
        vec_minmax(fmt,FloatMinMax::Max,vec_zero(fmt,false),vec_zero(fmt,true))!=vec_zero(fmt,false),
{lemma_vec_minmax_opposite_zero(profile,fmt);}
}
