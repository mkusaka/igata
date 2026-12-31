//! Exact opaque postcondition bridge for the concrete Q15 choice difference.
//! Separates a deliberately false query that exceeded the solver's resource
//! limit without weakening or changing the original concrete property.
#[path="wasm_simd_relaxed_q15.rs"]
pub mod wasm_simd_relaxed_q15;
use vstd::prelude::*;
use wasm_simd_relaxed_q15::*;
use wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
verus! {
#[verifier::opaque]
pub open spec fn q15_min_vectors_choices_distinct()->bool{
    vec_relaxed_q15(true,true,lane_splat(2,0x8000u64),lane_splat(2,0x8000u64))!=vec_relaxed_q15(false,true,lane_splat(2,0x8000u64),lane_splat(2,0x8000u64))
}
pub proof fn lemma_q15_min_vectors_distinct_exact()
    ensures q15_min_vectors_choices_distinct()==(vec_relaxed_q15(true,true,lane_splat(2,0x8000u64),lane_splat(2,0x8000u64))!=vec_relaxed_q15(false,true,lane_splat(2,0x8000u64),lane_splat(2,0x8000u64))),
{reveal(q15_min_vectors_choices_distinct);}
pub proof fn lemma_q15_min_vectors_distinct_wrapped()
    ensures q15_min_vectors_choices_distinct(),
{reveal(q15_min_vectors_choices_distinct);lemma_vec_relaxed_q15_min_pair_choices();}
}
