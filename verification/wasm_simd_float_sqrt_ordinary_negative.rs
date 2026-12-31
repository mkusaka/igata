mod wasm_simd_float_sqrt_ordinary;
use vstd::prelude::*;
use wasm_simd_float_sqrt_ordinary::*;
use wasm_simd_float_sqrt_ordinary::wasm_simd_float_sqrt::wasm_float_sqrt::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_non_nan_sqrt_lane_can_differ(fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>,i:nat)
    requires ordinary_sqrt_lane_pre(fmt,a,out,i),
    ensures !ordinary_sqrt_lane_eq(fmt,a,out,i),
{lemma_ordinary_sqrt_lane_wrapped(fmt,a,out,i);}
}
