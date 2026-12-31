//! False source-only standard integer unary/rounded avg contracts.
mod wasm_simd_integer_unary_avg;
use vstd::prelude::*;
use wasm_simd_integer_unary_avg::*;
use wasm_simd_integer_unary_avg::wasm_simd_integer::*;
use wasm_simd_integer_unary_avg::wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_integer_unary_avg::wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
proof fn incorrect_unary_abs_min_saturates(w:nat,a:u64)
    requires valid_integer_memory_width(w),lane_signed(w,a)==wasm_simd_integer::signed_min(w),
    ensures lane_signed(w,std_lane_unary(w,StdLaneUnary::Abs,a).unwrap())==wasm_simd_integer::signed_max(w),
{lemma_unary_signed_min_wrap(w,a);}
proof fn incorrect_unary_neg_min_saturates(w:nat,a:u64)
    requires valid_integer_memory_width(w),lane_signed(w,a)==wasm_simd_integer::signed_min(w),
    ensures lane_signed(w,std_lane_unary(w,StdLaneUnary::Neg,a).unwrap())==wasm_simd_integer::signed_max(w),
{lemma_unary_signed_min_wrap(w,a);}
proof fn incorrect_popcnt_all_ones_is_seven()
    ensures std_lane_unary(1,StdLaneUnary::Popcnt,255u64)==Some(7u64),
{lemma_unary_popcnt_bounds(255u64);}
proof fn incorrect_popcnt_i16_lane_allowed()
    ensures std_lane_unary(2,StdLaneUnary::Popcnt,0u64).is_some(),
{}
proof fn incorrect_average_rounds_down_odd_sum()
    ensures std_lane_avg_unsigned(1,0u64,1u64)==Some(0u64),
{lemma_std_avg_unsigned(1,0u64,1u64);}
proof fn incorrect_average_i32_lane_allowed()
    ensures std_lane_avg_unsigned(4,0u64,0u64).is_some(),
{}
proof fn incorrect_vector_unary_drops_valid_lane(w:nat,op:StdLaneUnary,a:Seq<u8>,i:nat)
    requires std_lane_unary_valid(w,op),lane_valid(a,w,i),
    ensures lane_extract(vec_std_unary(w,op,a).unwrap(),w,i)==None,
{lemma_vec_std_unary_lane(w,op,a,i);lemma_std_lane_unary_total(w,op,lane_extract(a,w,i).unwrap());}
proof fn incorrect_vector_avg_drops_valid_lane(w:nat,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires w==1||w==2,lane_valid(a,w,i),lane_valid(b,w,i),
    ensures lane_extract(vec_std_avg(w,a,b).unwrap(),w,i)==None,
{lemma_vec_std_avg_lane(w,a,b,i);lemma_std_avg_unsigned(w,lane_extract(a,w,i).unwrap(),lane_extract(b,w,i).unwrap());}
}
