mod wasm_simd_relaxed_dot_pair;
use vstd::prelude::*;
use wasm_simd_relaxed_dot_pair::*;
use wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::*;
use wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
proof fn incorrect_dot8_product_exceeds_i16(a:u8,b:u8,alt:bool)
    ensures dot8_product(alt,a,b)>32767||dot8_product(alt,a,b)< -32768,
{lemma_dot8_product_bounds(alt,a,b);}
proof fn incorrect_dot8_common_rhs_product_differs(a:u8,b:u8)
    requires b<128,
    ensures dot8_product(true,a,b)!=dot8_product(false,a,b),
{lemma_dot8_product_bounds(true,a,b);}
proof fn incorrect_dot8_pair_width32_saturates(alt:bool,a0:u8,a1:u8,b0:u8,b1:u8)
    ensures lane_signed(4,dot8_pair_word(4,alt,a0,a1,b0,b1))!=dot8_pair_sum(alt,a0,a1,b0,b1),
{lemma_dot8_pair_bounds(4,alt,a0,a1,b0,b1);}
proof fn incorrect_dot8_pair_common_choices_differ(a0:u8,a1:u8,b0:u8,b1:u8)
    requires b0<128,b1<128,
    ensures dot8_pair_word(2,false,a0,a1,b0,b1)!=dot8_pair_word(2,true,a0,a1,b0,b1),
{lemma_dot8_pair_common_domain(a0,a1,b0,b1);}
proof fn incorrect_pack_integer_word_differs(w:nat,f:spec_fn(nat)->u64,i:nat)
    requires valid_integer_memory_width(w),(i+1)*w<=16,
    ensures lane_extract(pack_int_words(w,f),w,i)!=Some(low_memory_word(f(i),w)),
{lemma_pack_int_word(w,f,i);}
proof fn incorrect_relaxed_dot8_whole_can_differ(deterministic:bool,alternate:bool,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires vec_dot8_pair_allowed(deterministic,alternate,a,b,out),
    ensures Some(out)!=vec_dot8_pair(deterministic,alternate,a,b),
{lemma_vec_dot8_pair_total_unique(deterministic,alternate,a,b);}
proof fn incorrect_relaxed_dot8_common_vector_differs(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),forall |j:int|0<=j<16==>#[trigger] b[j]<128,
    ensures vec_dot8_pair(false,true,a,b)!=vec_dot8_pair(false,false,a,b),
{lemma_vec_dot8_pair_common_domain(a,b);}
proof fn incorrect_relaxed_dot8_signed_unsigned_vector_same()
    ensures vec_dot8_pair(false,true,Seq::new(16,|i:int|1u8),Seq::new(16,|i:int|255u8))==
        vec_dot8_pair(false,false,Seq::new(16,|i:int|1u8),Seq::new(16,|i:int|255u8)),
{lemma_vec_dot8_pair_signed_unsigned_differs();}
}
