mod wasm_simd_standard_dot;
use vstd::prelude::*;
use wasm_simd_standard_dot::*;
use wasm_simd_standard_dot::wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::*;
use wasm_simd_standard_dot::wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
verus! {
proof fn incorrect_dot_i16_product_overflows(a:u64,b:u64)
    ensures dot_i16_product(a,b)>2147483647||dot_i16_product(a,b)< -2147483648,
{lemma_dot_i16_product_bound(a,b);}
proof fn incorrect_dot_i16_product_signed_readback_differs(a:u64,b:u64)
    ensures lane_signed(4,lane_encode(4,dot_i16_product(a,b)))!=dot_i16_product(a,b),
{lemma_dot_i16_product_bound(a,b);}
proof fn incorrect_standard_dot_whole_can_differ(a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires vec_dot_i16_allowed(a,b,out),
    ensures Some(out)!=vec_dot_i16(a,b),
{lemma_vec_dot_i16_total_unique(a,b);}
proof fn incorrect_standard_dot_min_pair_not_wrap()
    ensures vec_dot_i16(lane_splat(2,0x8000u64),lane_splat(2,0x8000u64))!=Some(lane_splat(4,0x8000_0000u64)),
{lemma_dot_i16_min_pair_wraps();}
}
