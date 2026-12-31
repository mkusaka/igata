//! False widening/narrowing SIMD source contracts.
mod wasm_simd_integer_width_ops;
use vstd::prelude::*;
use wasm_simd_integer_width_ops::*;
use wasm_simd_integer_width_ops::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::*;
use wasm_simd_integer_width_ops::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
verus! {
proof fn incorrect_widen_signed_negative_zero_ext(w:nat,a:u64)
    requires width_change_valid(w),lane_signed(w,a)<0,
    ensures lane_signed(2*w,width_widen_word(w,true,a))>=0,
{lemma_width_widen_exact(w,true,a);}
proof fn incorrect_widen_unsigned_sign_ext(w:nat,a:u64)
    requires width_change_valid(w),lane_unsigned(w,a)>0,
    ensures lane_unsigned(2*w,width_widen_word(w,false,a))==0,
{lemma_width_widen_exact(w,false,a);}
proof fn incorrect_extmul_unsigned_ignores_right()
    ensures width_extmul_word(1,false,2u64,3u64)==2u64,
{lemma_width_extmul_exact_bits(1,false,2u64,3u64);}
proof fn incorrect_pairadd_signed_omits_second(w:nat,a:u64,b:u64)
    requires width_pairwise_valid(w),lane_signed(w,b)>0,
    ensures lane_signed(2*w,width_pairadd_word(w,true,a,b))==lane_signed(w,a),
{lemma_width_pairadd_exact(w,true,a,b);}
proof fn incorrect_narrow_unsigned_reads_source_unsigned(w:nat,a:u64)
    requires width_narrow_valid(w),lane_signed(2*w,a)<0,
    ensures lane_unsigned(w,width_narrow_word(w,false,a))!=0,
{lemma_width_narrow_exact(w,false,a);}
proof fn incorrect_narrow_signed_ignores_upper_clamp(w:nat,a:u64)
    requires width_narrow_valid(w),lane_signed(2*w,a)>wasm_simd_integer_width_ops::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::signed_max(w),
    ensures lane_signed(w,width_narrow_word(w,true,a))==lane_signed(2*w,a),
{lemma_width_narrow_exact(w,true,a);}
proof fn incorrect_extend_high_uses_low_index(w:nat,i:nat)
    requires width_change_valid(w),(i+1)*(2*w)<=16,
    ensures width_half_index(w,true,i)==width_half_index(w,false,i),
{lemma_width_half_index(w,true,i);}
proof fn incorrect_narrow_second_vector_uses_first(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),lane_extract(a,2,0)!=lane_extract(b,2,0),
    ensures narrow_source(1,a,b,8)==lane_extract(a,2,0).unwrap(),
{}
}
