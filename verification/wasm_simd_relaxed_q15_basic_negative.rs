mod wasm_simd_relaxed_q15;
use vstd::prelude::*;
use wasm_simd_relaxed_q15::*;
use wasm_simd_relaxed_q15::wasm_simd_integer::*;
use wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
proof fn incorrect_q15_min_pair_raw_is_already_saturated(a:u64,b:u64)
    requires q15_min_pair(a,b),
    ensures q15_raw_round(a,b)==32767,
{lemma_q15_raw_bounds(a,b);}
proof fn incorrect_q15_overflow_outside_min_pair(a:u64,b:u64)
    requires !q15_min_pair(a,b),
    ensures q15_raw_round(a,b)>32767,
{lemma_q15_raw_bounds(a,b);}
proof fn incorrect_relaxed_alternate_min_saturates(a:u64,b:u64)
    requires q15_min_pair(a,b),
    ensures relaxed_q15_word(false,true,a,b)==0x7fffu64,
{lemma_q15_word_relation(false,true,a,b);}
proof fn incorrect_deterministic_q15_min_wraps(a:u64,b:u64)
    requires q15_min_pair(a,b),
    ensures relaxed_q15_word(true,true,a,b)==0x8000u64,
{lemma_q15_word_relation(true,true,a,b);}
proof fn incorrect_relaxed_non_min_choice_differs(a:u64,b:u64)
    requires !q15_min_pair(a,b),
    ensures relaxed_q15_word(false,true,a,b)!=q15_saturate(a,b),
{lemma_q15_word_relation(false,true,a,b);}
proof fn incorrect_i16_lane_byte_differs(v:Seq<u8>,i:nat)
    requires lane_valid(v,2,i),
    ensures word_byte(lane_extract(v,2,i).unwrap(),0)!=v[(2*i) as int],
{lemma_i16_lane_bytes(v,i);}
proof fn incorrect_same_i16_lanes_distinct_vectors(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),forall |i:nat|i<8==>lane_extract(a,2,i)==#[trigger] lane_extract(b,2,i),
    ensures a!=b,
{lemma_i16_vector_extensionality(a,b);}
proof fn incorrect_q15_whole_vector_can_differ(deterministic:bool,alternate:bool,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires vec_relaxed_q15_allowed(deterministic,alternate,a,b,out),
    ensures Some(out)!=vec_relaxed_q15(deterministic,alternate,a,b),
{lemma_vec_relaxed_q15_total_unique(deterministic,alternate,a,b);}
}
