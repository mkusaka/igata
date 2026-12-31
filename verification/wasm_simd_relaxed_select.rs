//! Independent Wasm 3.0 relaxed swizzle and lane-select choices over 16 bytes.
//! Separate fixed switches are interpreted homogeneously across each vector;
//! deterministic profile disables each alternate switch. No runtime invariant.
#[path="wasm_simd_bytes.rs"]
pub mod wasm_simd_bytes;
use vstd::prelude::*;
use wasm_simd_bytes::*;
use wasm_simd_bytes::wasm_semantics::*;
verus! {
pub ghost struct RelaxedSelectConfig{pub swizzle_r1:bool,pub laneselect_r1:bool}
pub open spec fn effective_swizzle_r1(deterministic:bool,cfg:RelaxedSelectConfig)->bool{!deterministic&&cfg.swizzle_r1}
pub open spec fn effective_laneselect_r1(deterministic:bool,cfg:RelaxedSelectConfig)->bool{!deterministic&&cfg.laneselect_r1}
pub open spec fn relaxed_swizzle_byte(deterministic:bool,cfg:RelaxedSelectConfig,a:Seq<u8>,index:u8)->u8{
    if index<16{a[index as int]}
    else if index>=128||!effective_swizzle_r1(deterministic,cfg){0u8}
    else{a[(index as int)%16]}
}
pub open spec fn relaxed_swizzle(deterministic:bool,cfg:RelaxedSelectConfig,a:Seq<u8>,indices:Seq<u8>)->Option<Seq<u8>>{
    if !vector_valid(a)||!vector_valid(indices){None}else{Some(Seq::new(16,|i:int|relaxed_swizzle_byte(deterministic,cfg,a,indices[i])))}
}
pub open spec fn relaxed_swizzle_allowed(deterministic:bool,cfg:RelaxedSelectConfig,a:Seq<u8>,indices:Seq<u8>,out:Seq<u8>)->bool{
    vector_valid(a)&&vector_valid(indices)&&vector_valid(out)&&forall |i:int|0<=i<16==>
        #[trigger] out[i]==relaxed_swizzle_byte(deterministic,cfg,a,indices[i])
}
pub proof fn lemma_relaxed_swizzle_total_unique(deterministic:bool,cfg:RelaxedSelectConfig,a:Seq<u8>,indices:Seq<u8>)
    requires vector_valid(a),vector_valid(indices),
    ensures relaxed_swizzle(deterministic,cfg,a,indices).is_some(),
        relaxed_swizzle_allowed(deterministic,cfg,a,indices,relaxed_swizzle(deterministic,cfg,a,indices).unwrap()),
        forall |out:Seq<u8>| #[trigger] relaxed_swizzle_allowed(deterministic,cfg,a,indices,out)==>Some(out)==relaxed_swizzle(deterministic,cfg,a,indices),
{
    let z=relaxed_swizzle(deterministic,cfg,a,indices).unwrap();
    assert forall |out:Seq<u8>| #[trigger] relaxed_swizzle_allowed(deterministic,cfg,a,indices,out) implies Some(out)==relaxed_swizzle(deterministic,cfg,a,indices) by{
        assert(out =~= z);
    }
}
pub proof fn lemma_relaxed_swizzle_standard(deterministic:bool,cfg:RelaxedSelectConfig,a:Seq<u8>,indices:Seq<u8>)
    requires vector_valid(a),vector_valid(indices),!effective_swizzle_r1(deterministic,cfg),
    ensures relaxed_swizzle(deterministic,cfg,a,indices)==swizzle(a,indices),
{
    let z=relaxed_swizzle(deterministic,cfg,a,indices).unwrap();let expected=swizzle(a,indices).unwrap();
    lemma_swizzle_bytes(a,indices);assert(z =~= expected);
}
pub proof fn lemma_relaxed_swizzle_common_indices(cfg:RelaxedSelectConfig,a:Seq<u8>,indices:Seq<u8>)
    requires vector_valid(a),vector_valid(indices),forall |i:int|0<=i<16==>#[trigger] indices[i]<16||indices[i]>=128,
    ensures relaxed_swizzle(false,cfg,a,indices)==swizzle(a,indices),
{
    let z=relaxed_swizzle(false,cfg,a,indices).unwrap();let expected=swizzle(a,indices).unwrap();lemma_swizzle_bytes(a,indices);
    assert(z =~= expected)by{assert forall |i:int|0<=i<16 implies #[trigger] z[i]==expected[i] by{assert(indices[i]<16||indices[i]>=128);}}
}
pub proof fn lemma_relaxed_swizzle_16_differs(cfg:RelaxedSelectConfig)
    requires cfg.swizzle_r1,
    ensures relaxed_swizzle(false,cfg,Seq::new(16,|i:int|171u8),Seq::new(16,|i:int|16u8))!=
      relaxed_swizzle(true,cfg,Seq::new(16,|i:int|171u8),Seq::new(16,|i:int|16u8)),
{
    let a=Seq::new(16,|i:int|171u8);let idx=Seq::new(16,|i:int|16u8);
    let z=relaxed_swizzle(false,cfg,a,idx).unwrap();let expected=relaxed_swizzle(true,cfg,a,idx).unwrap();
    assert(z[0]==171u8&&expected[0]==0u8);
}
pub open spec fn lane_high_byte(w:nat,j:nat)->nat{(((j/w)+1)*w-1) as nat}
pub open spec fn expanded_sign_mask(mask:Seq<u8>,w:nat,j:nat)->u8{
    if mask[lane_high_byte(w,j) as int]&0x80u8!=0{255u8}else{0u8}
}
pub proof fn lemma_lane_high_byte_valid(mask:Seq<u8>,w:nat,j:nat)
    requires vector_valid(mask),valid_integer_memory_width(w),j<16,
    ensures j<=lane_high_byte(w,j)<16,expanded_sign_mask(mask,w,j)==0||expanded_sign_mask(mask,w,j)==255,
{lemma_lane_covers_byte(mask,w,j);}
pub open spec fn select_mask_byte(deterministic:bool,cfg:RelaxedSelectConfig,mask:Seq<u8>,w:nat,j:nat)->u8{
    if effective_laneselect_r1(deterministic,cfg){expanded_sign_mask(mask,w,j)}else{mask[j as int]}
}
pub open spec fn relaxed_laneselect(deterministic:bool,cfg:RelaxedSelectConfig,w:nat,a:Seq<u8>,b:Seq<u8>,mask:Seq<u8>)->Option<Seq<u8>>{
    if !valid_integer_memory_width(w)||!vector_valid(a)||!vector_valid(b)||!vector_valid(mask){None}else{
        Some(Seq::new(16,|j:int|{let m=select_mask_byte(deterministic,cfg,mask,w,j as nat);(a[j]&m)|(b[j]&!m)}))
    }
}
pub open spec fn relaxed_laneselect_allowed(deterministic:bool,cfg:RelaxedSelectConfig,w:nat,a:Seq<u8>,b:Seq<u8>,mask:Seq<u8>,out:Seq<u8>)->bool{
    valid_integer_memory_width(w)&&vector_valid(a)&&vector_valid(b)&&vector_valid(mask)&&vector_valid(out)&&forall |j:int|0<=j<16==>
        #[trigger] out[j]=={let m=select_mask_byte(deterministic,cfg,mask,w,j as nat);(a[j]&m)|(b[j]&!m)}
}
pub proof fn lemma_relaxed_laneselect_total_unique(deterministic:bool,cfg:RelaxedSelectConfig,w:nat,a:Seq<u8>,b:Seq<u8>,mask:Seq<u8>)
    requires valid_integer_memory_width(w),vector_valid(a),vector_valid(b),vector_valid(mask),
    ensures relaxed_laneselect(deterministic,cfg,w,a,b,mask).is_some(),
        relaxed_laneselect_allowed(deterministic,cfg,w,a,b,mask,relaxed_laneselect(deterministic,cfg,w,a,b,mask).unwrap()),
        forall |out:Seq<u8>| #[trigger] relaxed_laneselect_allowed(deterministic,cfg,w,a,b,mask,out)==>Some(out)==relaxed_laneselect(deterministic,cfg,w,a,b,mask),
{
    let z=relaxed_laneselect(deterministic,cfg,w,a,b,mask).unwrap();
    assert forall |out:Seq<u8>| #[trigger] relaxed_laneselect_allowed(deterministic,cfg,w,a,b,mask,out) implies Some(out)==relaxed_laneselect(deterministic,cfg,w,a,b,mask) by{
        assert(out =~= z);
    }
}
pub proof fn lemma_relaxed_laneselect_standard(deterministic:bool,cfg:RelaxedSelectConfig,w:nat,a:Seq<u8>,b:Seq<u8>,mask:Seq<u8>)
    requires valid_integer_memory_width(w),vector_valid(a),vector_valid(b),vector_valid(mask),!effective_laneselect_r1(deterministic,cfg),
    ensures relaxed_laneselect(deterministic,cfg,w,a,b,mask)==bitselect(a,b,mask),
{
    let z=relaxed_laneselect(deterministic,cfg,w,a,b,mask).unwrap();let expected=bitselect(a,b,mask).unwrap();lemma_bitselect_mask(a,b,mask);assert(z =~= expected);
}
pub open spec fn lane_uniform_mask(mask:Seq<u8>,w:nat)->bool{
    vector_valid(mask)&&valid_integer_memory_width(w)&&forall |j:nat|j<16==>
        (#[trigger] mask[j as int]==mask[lane_high_byte(w,j) as int]&&(mask[j as int]==0||mask[j as int]==255))
}
pub proof fn lemma_uniform_mask_choices_agree(cfg:RelaxedSelectConfig,w:nat,a:Seq<u8>,b:Seq<u8>,mask:Seq<u8>)
    requires vector_valid(a),vector_valid(b),lane_uniform_mask(mask,w),
    ensures relaxed_laneselect(false,cfg,w,a,b,mask)==bitselect(a,b,mask),
{
    let z=relaxed_laneselect(false,cfg,w,a,b,mask).unwrap();let expected=bitselect(a,b,mask).unwrap();lemma_bitselect_mask(a,b,mask);
    assert(z =~= expected)by{
        assert forall |j:int|0<=j<16 implies #[trigger] z[j]==expected[j] by{
            let i=j as nat;lemma_lane_high_byte_valid(mask,w,i);assert(mask[i as int]==mask[lane_high_byte(w,i) as int]&&(mask[i as int]==0||mask[i as int]==255));
            assert((0u8&0x80u8)==0&&(255u8&0x80u8)!=0)by(bit_vector);
            assert(expanded_sign_mask(mask,w,i)==mask[i as int]);
        }
    }
}
pub proof fn lemma_relaxed_laneselect_mixed_mask_differs(cfg:RelaxedSelectConfig,w:nat)
    requires cfg.laneselect_r1,valid_integer_memory_width(w),
    ensures relaxed_laneselect(false,cfg,w,Seq::new(16,|j:int|255u8),Seq::new(16,|j:int|0u8),Seq::new(16,|j:int|1u8))!=
        relaxed_laneselect(true,cfg,w,Seq::new(16,|j:int|255u8),Seq::new(16,|j:int|0u8),Seq::new(16,|j:int|1u8)),
{
    let a=Seq::new(16,|j:int|255u8);let b=Seq::new(16,|j:int|0u8);let m=Seq::new(16,|j:int|1u8);
    let z=relaxed_laneselect(false,cfg,w,a,b,m).unwrap();let expected=relaxed_laneselect(true,cfg,w,a,b,m).unwrap();
    lemma_lane_high_byte_valid(m,w,0);
    assert(m[lane_high_byte(w,0) as int]==1u8);assert((1u8&0x80u8)==0)by(bit_vector);
    assert((255u8&0u8)|(0u8&!0u8)==0u8&&(255u8&1u8)|(0u8&!1u8)==1u8)by(bit_vector);
    assert(z[0]==0u8&&expected[0]==1u8);
}
}
