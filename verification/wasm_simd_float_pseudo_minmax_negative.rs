mod wasm_simd_float_pseudo_minmax;
use vstd::prelude::*;
use wasm_simd_float_pseudo_minmax::*;
use wasm_simd_float_pseudo_minmax::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_pseudo_minmax::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_pseudo_strict_rhs_not_selected(op:FloatMinMax,a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),pseudo_minmax_choose_rhs(op,a,b),
    ensures pseudo_minmax(op,a,b)!=b,
{lemma_pseudo_minmax_lane(op,a,b);}
proof fn incorrect_unordered_pseudo_lane_changes_left(op:FloatMinMax,a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),float_nan(a)||float_nan(b)||float_eq(a,b),
    ensures pseudo_minmax(op,a,b)!=a,
{lemma_pseudo_minmax_lane(op,a,b);}
proof fn incorrect_pseudo_vector_can_differ(fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires vec_pseudo_minmax_allowed(fmt,op,a,b,out),
    ensures out!=vec_pseudo_minmax(fmt,op,a,b),
{lemma_vec_pseudo_minmax_unique(fmt,op,a,b,out);}
proof fn incorrect_pseudo_opposite_zero_changes_left(fmt:FloatFormat,op:FloatMinMax,negative_left:bool)
    ensures vec_pseudo_minmax(fmt,op,pseudo_zero_vec(fmt,negative_left),pseudo_zero_vec(fmt,!negative_left))!=pseudo_zero_vec(fmt,negative_left),
{lemma_vec_pseudo_opposite_zero(fmt,op,negative_left);}
proof fn incorrect_pseudo_left_nan_changes_payload(fmt:FloatFormat,op:FloatMinMax,v:FloatBits,b:Seq<u8>)
    requires float_format(v)==fmt,float_nan(v),float_vec_valid(b),
    ensures vec_pseudo_minmax(fmt,op,pack_float_values(fmt,|i:nat|v),b)!=pack_float_values(fmt,|i:nat|v),
{lemma_vec_pseudo_left_nan_bits(fmt,op,v,b);}
}
