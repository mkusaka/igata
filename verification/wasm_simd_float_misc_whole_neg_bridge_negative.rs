mod wasm_simd_float_misc_whole_neg_bridge;
use vstd::prelude::*;
use wasm_simd_float_misc_whole_neg_bridge::*;
use wasm_simd_float_misc_whole_neg_bridge::wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_misc_whole_neg_bridge::wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_vec_neg_twice_changes_bits_wrapped(fmt:FloatFormat,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures !vec_neg_involution_post(fmt,a),
{lemma_vec_neg_involution_wrapped(fmt,a);}
}
