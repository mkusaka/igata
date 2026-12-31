//! Independent standard i32x4.dot_i16x8_s source math: two adjacent signed
//! i16 products (each representable in i32), sum modulo 2^32 per result lane.
#[path="wasm_simd_relaxed_dot_add.rs"]
pub mod wasm_simd_relaxed_dot_add;
use vstd::prelude::*;
use wasm_simd_relaxed_dot_add::*;
use wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::*;
use wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::*;
use wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub open spec fn dot_i16_product(a:u64,b:u64)->int{lane_signed(2,a)*lane_signed(2,b)}
pub proof fn lemma_dot_i16_product_bound(a:u64,b:u64)
    ensures -2147483648<=dot_i16_product(a,b)<=2147483647,
        lane_signed(4,lane_encode(4,dot_i16_product(a,b)))==dot_i16_product(a,b),
{
    lemma_lane_range(2,a);lemma_lane_range(2,b);let x=lane_signed(2,a);let y=lane_signed(2,b);let z=dot_i16_product(a,b);
    if x>=0&&y>=0 {assert(0<=z<=32767*32767)by(nonlinear_arith)requires z==x*y,0<=x<=32767,0<=y<=32767;}
    else if x<0&&y<0 {assert(0<=z<=32768*32768)by(nonlinear_arith)requires z==x*y,-32768<=x<0,-32768<=y<0;}
    else if x<0{assert(-32768*32767<=z<=0)by(nonlinear_arith)requires z==x*y,-32768<=x<0,0<=y<=32767;}
    else{assert(-32768*32767<=z<=0)by(nonlinear_arith)requires z==x*y,0<=x<=32767,-32768<=y<0;}
    lemma_signed_encode(4,z);
}
pub open spec fn dot_i16_word(a:Seq<u8>,b:Seq<u8>,i:nat)->u64{
    lane_encode(4,dot_i16_product(lane_extract(a,2,2*i).unwrap(),lane_extract(b,2,2*i).unwrap())+
        dot_i16_product(lane_extract(a,2,2*i+1).unwrap(),lane_extract(b,2,2*i+1).unwrap()))
}
pub open spec fn vec_dot_i16(a:Seq<u8>,b:Seq<u8>)->Option<Seq<u8>>{
    if !vector_valid(a)||!vector_valid(b){None}else{Some(pack_int_words(4,|i:nat|dot_i16_word(a,b,i)))}
}
pub open spec fn vec_dot_i16_allowed(a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)->bool{
    vector_valid(a)&&vector_valid(b)&&vector_valid(out)&&forall |i:nat|i<4==>#[trigger] lane_extract(out,4,i)==Some(dot_i16_word(a,b,i))
}
pub proof fn lemma_vec_dot_i16_lane(a:Seq<u8>,b:Seq<u8>,i:nat)
    requires vector_valid(a),vector_valid(b),i<4,
    ensures vec_dot_i16(a,b).is_some(),vector_valid(vec_dot_i16(a,b).unwrap()),
        lane_extract(vec_dot_i16(a,b).unwrap(),4,i)==Some(dot_i16_word(a,b,i)),
{
    let p=dot_i16_product(lane_extract(a,2,2*i).unwrap(),lane_extract(b,2,2*i).unwrap());
    let q=dot_i16_product(lane_extract(a,2,2*i+1).unwrap(),lane_extract(b,2,2*i+1).unwrap());
    lemma_lane_encoded(4,p+q);lemma_pack_int_word(4,|j:nat|dot_i16_word(a,b,j),i);
}
pub proof fn lemma_vec_dot_i16_total_unique(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),
    ensures vec_dot_i16_allowed(a,b,vec_dot_i16(a,b).unwrap()),
        forall |out:Seq<u8>| #[trigger] vec_dot_i16_allowed(a,b,out)==>Some(out)==vec_dot_i16(a,b),
{
    let z=vec_dot_i16(a,b).unwrap();lemma_vec_dot_i16_lane(a,b,0);
    assert forall |i:nat|i<4 implies #[trigger] lane_extract(z,4,i)==Some(dot_i16_word(a,b,i)) by{lemma_vec_dot_i16_lane(a,b,i);}
    assert forall |out:Seq<u8>| #[trigger] vec_dot_i16_allowed(a,b,out) implies Some(out)==vec_dot_i16(a,b) by{
        assert forall |i:nat|i<4 implies lane_extract(out,4,i)==#[trigger] lane_extract(z,4,i) by{assert(lane_extract(out,4,i)==Some(dot_i16_word(a,b,i)));}
        lemma_i32_vector_extensionality(out,z);
    }
}
pub proof fn lemma_dot_i16_min_pair_wraps()
    ensures vec_dot_i16(lane_splat(2,0x8000u64),lane_splat(2,0x8000u64))==Some(lane_splat(4,0x8000_0000u64)),
{
    let a=lane_splat(2,0x8000u64);let b=lane_splat(4,0x8000_0000u64);let z=vec_dot_i16(a,a).unwrap();
    lemma_splat_lane(2,0x8000u64,0);lemma_splat_lane(4,0x8000_0000u64,0);lemma_vec_dot_i16_lane(a,a,0);
    lemma_signed_encode(2,-32768);assert((-32768int)%65536==32768)by(compute_only);assert(lane_encode(2,-32768)==0x8000u64);assert(lane_signed(2,0x8000u64)==-32768);
    assert(dot_i16_product(0x8000u64,0x8000u64)==1073741824);
    assert(2147483648int%4294967296==2147483648)by(compute_only);assert(lane_encode(4,2147483648)==0x8000_0000u64);
    assert(low_memory_word(0x8000u64,2)==0x8000u64&&low_memory_word(0x8000_0000u64,4)==0x8000_0000u64)by(bit_vector);
    assert forall |i:nat|i<4 implies lane_extract(z,4,i)==#[trigger] lane_extract(b,4,i) by{
        lemma_splat_lane(2,0x8000u64,2*i);lemma_splat_lane(2,0x8000u64,2*i+1);lemma_splat_lane(4,0x8000_0000u64,i);lemma_vec_dot_i16_lane(a,a,i);
        assert(lane_extract(a,2,2*i)==Some(0x8000u64)&&lane_extract(a,2,2*i+1)==Some(0x8000u64));
        assert(lane_extract(b,4,i)==Some(0x8000_0000u64));assert(dot_i16_word(a,a,i)==0x8000_0000u64);
    }
    lemma_i32_vector_extensionality(z,b);
}
}
