//! Independent WebAssembly standard SIMD any_true/all_true/bitmask (i32 results).
#[path="wasm_simd_integer.rs"]
pub mod wasm_simd_integer;
use vstd::prelude::*;
use wasm_simd_integer::*;
use wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub open spec fn std_any_true(v:Seq<u8>)->Option<u32>{
    if !vector_valid(v){None}else{Some(if exists |i:int|0<=i<16&&#[trigger] v[i]!=0u8{1u32}else{0u32})}
}
pub open spec fn std_all_true(w:nat,v:Seq<u8>)->Option<u32>{
    if !valid_integer_memory_width(w)||!vector_valid(v){None}else{Some(if forall |i:nat|(i+1)*w<=16==>#[trigger] lane_extract(v,w,i)!=Some(0u64){1u32}else{0u32})}
}
pub open spec fn std_lane_msb(w:nat,v:Seq<u8>,i:nat)->bool{lane_signed(w,lane_extract(v,w,i).unwrap())<0}
pub open spec fn std_bitmask_prefix(w:nat,v:Seq<u8>,n:nat)->u32
    decreases n,
{
    if n==0{0u32}else{
        std_bitmask_prefix(w,v,(n-1) as nat)|if std_lane_msb(w,v,(n-1) as nat){1u32<<((n-1) as u32)}else{0u32}
    }
}
pub open spec fn std_bitmask(w:nat,v:Seq<u8>)->Option<u32>{
    if !valid_integer_memory_width(w)||!vector_valid(v){None}else{Some(std_bitmask_prefix(w,v,16nat/w))}
}
pub open spec fn mask_bit(x:u32,i:u32)->bool{((x>>i)&1u32)==1u32}
pub proof fn lemma_std_any_true(v:Seq<u8>)
    requires vector_valid(v),
    ensures std_any_true(v).is_some(),std_any_true(v).unwrap()<=1,
        std_any_true(v)==Some(0u32)<==>(forall |i:int|0<=i<16==>#[trigger] v[i]==0u8),
        std_any_true(v)==Some(1u32)<==>(exists |i:int|0<=i<16&&#[trigger] v[i]!=0u8),
{}
pub proof fn lemma_std_all_true(w:nat,v:Seq<u8>)
    requires valid_integer_memory_width(w),vector_valid(v),
    ensures std_all_true(w,v).is_some(),std_all_true(w,v).unwrap()<=1,
        std_all_true(w,v)==Some(1u32)<==>(forall |i:nat|(i+1)*w<=16==>#[trigger] lane_extract(v,w,i)!=Some(0u64)),
        std_all_true(w,v)==Some(0u32)<==>(exists |i:nat|(i+1)*w<=16&&#[trigger] lane_extract(v,w,i)==Some(0u64)),
{}
pub proof fn lemma_std_bitmask_prefix_bit(w:nat,v:Seq<u8>,n:nat,i:u32)
    requires valid_integer_memory_width(w),vector_valid(v),n<=16,n*w<=16,i<32,
    ensures mask_bit(std_bitmask_prefix(w,v,n),i)==(if (i as nat)<n{std_lane_msb(w,v,i as nat)}else{false}),
    decreases n,
{
    if n==0{assert(mask_bit(0u32,i)==false)by(bit_vector)requires i<32;}
    else{
        let k=(n-1) as nat;let j=k as u32;assert(k<n&&k*w<=16)by(nonlinear_arith)requires k<n,n*w<=16;
        assert(j<16&&k==j as nat);
        lemma_std_bitmask_prefix_bit(w,v,k,i);
        let prev=std_bitmask_prefix(w,v,k);let flag=std_lane_msb(w,v,k);let extra=if flag{1u32<<j}else{0u32};
        assert(mask_bit(prev|extra,i)==(mask_bit(prev,i)||mask_bit(extra,i)))by(bit_vector)requires i<32;
        assert(mask_bit(extra,i)==(flag&&i==j))by(bit_vector)requires i<32,j<32,extra==if flag{1u32<<j}else{0u32};
        assert(std_bitmask_prefix(w,v,n)==prev|extra);
    }
}
pub proof fn lemma_std_bitmask_all_bits(w:nat,v:Seq<u8>)
    requires valid_integer_memory_width(w),vector_valid(v),
    ensures std_bitmask(w,v).is_some(),
        forall |i:u32|i<32==>#[trigger] mask_bit(std_bitmask(w,v).unwrap(),i)==(if (i as nat+1)*w<=16{std_lane_msb(w,v,i as nat)}else{false}),
{
    let n=16nat/w;
    if w==1{assert(n==16&&n*w==16);}else if w==2{assert(n==8&&n*w==16);}else if w==4{assert(n==4&&n*w==16);}else{assert(w==8&&n==2&&n*w==16);}
    assert(n<=16&&n*w==16);
    assert forall |i:u32|i<32 implies #[trigger] mask_bit(std_bitmask(w,v).unwrap(),i)==(if (i as nat+1)*w<=16{std_lane_msb(w,v,i as nat)}else{false}) by{
        assert((i as nat)<n<==>(i as nat+1)*w<=16)by(nonlinear_arith)requires w>0,n*w==16;
        lemma_std_bitmask_prefix_bit(w,v,n,i);
    }
}
}
