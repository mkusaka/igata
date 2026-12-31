mod wasm_simd_relaxed_q15_choice_bridge;
use vstd::prelude::*;
use wasm_simd_relaxed_q15_choice_bridge::*;
verus! {
proof fn incorrect_q15_min_vectors_choices_same_wrapped()
    ensures !q15_min_vectors_choices_distinct(),
{lemma_q15_min_vectors_distinct_wrapped();}
}
