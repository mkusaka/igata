mod wasm_simd_relaxed_dot_add;
use vstd::prelude::*;
use wasm_simd_relaxed_dot_add::*;
use wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::*;
use wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
proof fn incorrect_i32_lane_byte_differs(v:Seq<u8>,i:nat,k:nat)
    requires lane_valid(v,4,i),k<4,
    ensures word_byte(lane_extract(v,4,i).unwrap(),k)!=v[(4*i+k) as int],
{lemma_i32_lane_byte(v,i,k);}
proof fn incorrect_i32_lanes_equal_vectors_distinct(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),forall |i:nat|i<4==>lane_extract(a,4,i)==#[trigger] lane_extract(b,4,i),
    ensures a!=b,
{lemma_i32_vector_extensionality(a,b);}
proof fn incorrect_relaxed_dot_add_whole_differs(deterministic:bool,cfg:RelaxedDotConfig,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,out:Seq<u8>)
    requires vec_relaxed_dot_add_allowed(deterministic,cfg,a,b,c,out),
    ensures Some(out)!=vec_relaxed_dot_add(deterministic,cfg,a,b,c),
{lemma_vec_relaxed_dot_add_total_unique(deterministic,cfg,a,b,c);}
proof fn incorrect_dot_add_common_pair_differs(a:Seq<u8>,b:Seq<u8>,w:nat,alt:bool,i:nat)
    requires vector_valid(a),vector_valid(b),w==2||w==4,i<8,b[(2*i) as int]<128,b[(2*i+1) as int]<128,
    ensures dot_add_pair_value(w,alt,a,b,i)!=dot_add_pair_value(2,false,a,b,i),
{lemma_dot_add_pair_common(a,b,w,alt,i);}
proof fn incorrect_dot_add_common_vector_differs(cfg:RelaxedDotConfig,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires vector_valid(a),vector_valid(b),vector_valid(c),forall |j:int|0<=j<16==>#[trigger] b[j]<128,
    ensures vec_relaxed_dot_add(false,cfg,a,b,c)!=vec_relaxed_dot_add(true,cfg,a,b,c),
{lemma_vec_relaxed_dot_add_common(cfg,a,b,c);}
proof fn incorrect_deterministic_dot_add_config_changes_bits(cfg:RelaxedDotConfig,other:RelaxedDotConfig,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires vector_valid(a),vector_valid(b),vector_valid(c),
    ensures vec_relaxed_dot_add(true,cfg,a,b,c)!=vec_relaxed_dot_add(true,other,a,b,c),
{lemma_vec_relaxed_dot_add_deterministic_ignores_config(cfg,other,a,b,c);}
proof fn incorrect_dot_add_pair_width_and_rhs_must_couple(cfg:RelaxedDotConfig)
    requires cfg.dot_r1!=cfg.dot_add_r1,
    ensures dot_add_rhs_alt(false,cfg)==(dot_add_pair_width(false,cfg)==4),
{}
proof fn incorrect_dot_add_pair_width_choices_same()
    ensures vec_relaxed_dot_add(false,RelaxedDotConfig{dot_r1:true,dot_add_r1:false},Seq::new(16,|j:int|128u8),Seq::new(16,|j:int|255u8),Seq::new(16,|j:int|0u8))==
        vec_relaxed_dot_add(false,RelaxedDotConfig{dot_r1:true,dot_add_r1:true},Seq::new(16,|j:int|128u8),Seq::new(16,|j:int|255u8),Seq::new(16,|j:int|0u8)),
{lemma_relaxed_dot_add_pair_width_diverges();}
}
