//! False standard SIMD reduction contracts.
mod wasm_simd_integer_reductions;
use vstd::prelude::*;
use wasm_simd_integer_reductions::*;
use wasm_simd_integer_reductions::wasm_simd_integer::*;
use wasm_simd_integer_reductions::wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_integer_reductions::wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
proof fn incorrect_any_true_misses_nonzero(v:Seq<u8>,i:int)
    requires vector_valid(v),0<=i<16,v[i]!=0u8,
    ensures std_any_true(v)==Some(0u32),
{lemma_std_any_true(v);}
proof fn incorrect_any_true_zero_vector_is_true(v:Seq<u8>)
    requires vector_valid(v),forall |i:int|0<=i<16==>#[trigger] v[i]==0u8,
    ensures std_any_true(v)==Some(1u32),
{lemma_std_any_true(v);}
proof fn incorrect_all_true_accepts_zero_lane(w:nat,v:Seq<u8>,i:nat)
    requires valid_integer_memory_width(w),lane_valid(v,w,i),lane_extract(v,w,i)==Some(0u64),
    ensures std_all_true(w,v)==Some(1u32),
{lemma_std_all_true(w,v);}
proof fn incorrect_all_true_nonzero_is_false(w:nat,v:Seq<u8>)
    requires valid_integer_memory_width(w),vector_valid(v),forall |i:nat|(i+1)*w<=16==>#[trigger] lane_extract(v,w,i)!=Some(0u64),
    ensures std_all_true(w,v)==Some(0u32),
{lemma_std_all_true(w,v);}
proof fn incorrect_bitmask_drops_negative_lane(w:nat,v:Seq<u8>,i:u32)
    requires valid_integer_memory_width(w),lane_valid(v,w,i as nat),i<32,std_lane_msb(w,v,i as nat),
    ensures !mask_bit(std_bitmask(w,v).unwrap(),i),
{lemma_std_bitmask_all_bits(w,v);}
proof fn incorrect_bitmask_sets_nonnegative_lane(w:nat,v:Seq<u8>,i:u32)
    requires valid_integer_memory_width(w),lane_valid(v,w,i as nat),i<32,!std_lane_msb(w,v,i as nat),
    ensures mask_bit(std_bitmask(w,v).unwrap(),i),
{lemma_std_bitmask_all_bits(w,v);}
proof fn incorrect_bitmask_sets_unused_high_lane(w:nat,v:Seq<u8>,i:u32)
    requires valid_integer_memory_width(w),vector_valid(v),i<32,(i as nat+1)*w>16,
    ensures mask_bit(std_bitmask(w,v).unwrap(),i),
{lemma_std_bitmask_all_bits(w,v);}
}
