mod wasm_simd_relaxed_select;
use vstd::prelude::*;
use wasm_simd_relaxed_select::*;
use wasm_simd_relaxed_select::wasm_simd_bytes::*;
use wasm_simd_relaxed_select::wasm_simd_bytes::wasm_semantics::*;
verus! {
proof fn incorrect_relaxed_swizzle_negative_index_nonzero(cfg:RelaxedSelectConfig,a:Seq<u8>,index:u8)
    requires vector_valid(a),index>=128,
    ensures relaxed_swizzle_byte(false,cfg,a,index)!=0,
{}
proof fn incorrect_standard_swizzle_differs(deterministic:bool,cfg:RelaxedSelectConfig,a:Seq<u8>,indices:Seq<u8>)
    requires vector_valid(a),vector_valid(indices),!effective_swizzle_r1(deterministic,cfg),
    ensures relaxed_swizzle(deterministic,cfg,a,indices)!=swizzle(a,indices),
{lemma_relaxed_swizzle_standard(deterministic,cfg,a,indices);}
proof fn incorrect_common_swizzle_indices_differs(cfg:RelaxedSelectConfig,a:Seq<u8>,indices:Seq<u8>)
    requires vector_valid(a),vector_valid(indices),forall |i:int|0<=i<16==>#[trigger] indices[i]<16||indices[i]>=128,
    ensures relaxed_swizzle(false,cfg,a,indices)!=swizzle(a,indices),
{lemma_relaxed_swizzle_common_indices(cfg,a,indices);}
proof fn incorrect_swizzle_index16_choices_same(cfg:RelaxedSelectConfig)
    requires cfg.swizzle_r1,
    ensures relaxed_swizzle(false,cfg,Seq::new(16,|i:int|171u8),Seq::new(16,|i:int|16u8))==
        relaxed_swizzle(true,cfg,Seq::new(16,|i:int|171u8),Seq::new(16,|i:int|16u8)),
{lemma_relaxed_swizzle_16_differs(cfg);}
proof fn incorrect_relaxed_swizzle_can_differ(deterministic:bool,cfg:RelaxedSelectConfig,a:Seq<u8>,indices:Seq<u8>,out:Seq<u8>)
    requires relaxed_swizzle_allowed(deterministic,cfg,a,indices,out),
    ensures Some(out)!=relaxed_swizzle(deterministic,cfg,a,indices),
{lemma_relaxed_swizzle_total_unique(deterministic,cfg,a,indices);}
proof fn incorrect_standard_laneselect_differs(deterministic:bool,cfg:RelaxedSelectConfig,w:nat,a:Seq<u8>,b:Seq<u8>,mask:Seq<u8>)
    requires valid_integer_memory_width(w),vector_valid(a),vector_valid(b),vector_valid(mask),!effective_laneselect_r1(deterministic,cfg),
    ensures relaxed_laneselect(deterministic,cfg,w,a,b,mask)!=bitselect(a,b,mask),
{lemma_relaxed_laneselect_standard(deterministic,cfg,w,a,b,mask);}
proof fn incorrect_uniform_lane_mask_choices_differ(cfg:RelaxedSelectConfig,w:nat,a:Seq<u8>,b:Seq<u8>,mask:Seq<u8>)
    requires vector_valid(a),vector_valid(b),lane_uniform_mask(mask,w),
    ensures relaxed_laneselect(false,cfg,w,a,b,mask)!=bitselect(a,b,mask),
{lemma_uniform_mask_choices_agree(cfg,w,a,b,mask);}
proof fn incorrect_mixed_lane_mask_choices_same(cfg:RelaxedSelectConfig,w:nat)
    requires cfg.laneselect_r1,valid_integer_memory_width(w),
    ensures relaxed_laneselect(false,cfg,w,Seq::new(16,|j:int|255u8),Seq::new(16,|j:int|0u8),Seq::new(16,|j:int|1u8))==
        relaxed_laneselect(true,cfg,w,Seq::new(16,|j:int|255u8),Seq::new(16,|j:int|0u8),Seq::new(16,|j:int|1u8)),
{lemma_relaxed_laneselect_mixed_mask_differs(cfg,w);}
proof fn incorrect_relaxed_laneselect_can_differ(deterministic:bool,cfg:RelaxedSelectConfig,w:nat,a:Seq<u8>,b:Seq<u8>,mask:Seq<u8>,out:Seq<u8>)
    requires relaxed_laneselect_allowed(deterministic,cfg,w,a,b,mask,out),
    ensures Some(out)!=relaxed_laneselect(deterministic,cfg,w,a,b,mask),
{lemma_relaxed_laneselect_total_unique(deterministic,cfg,w,a,b,mask);}
}
