//! Independent standard SIMD integer abs/neg/popcnt and rounded unsigned average.
//! No generated/native instruction or resource claim.
#[path="wasm_simd_integer.rs"]
pub mod wasm_simd_integer;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse;
use wasm_simd_integer::*;
use wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub ghost enum StdLaneUnary{Abs,Neg,Popcnt}
pub open spec fn std_lane_unary_valid(w:nat,op:StdLaneUnary)->bool{
    valid_integer_memory_width(w)&&(!matches!(op,StdLaneUnary::Popcnt)||w==1)
}
pub open spec fn std_lane_unary_math(w:nat,op:StdLaneUnary,a:u64)->int{
    match op{
        StdLaneUnary::Abs=>if lane_signed(w,a)<0{-lane_signed(w,a)}else{lane_signed(w,a)},
        StdLaneUnary::Neg=> -lane_signed(w,a),
        StdLaneUnary::Popcnt=>count_set_bits(a,8) as int,
    }
}
pub open spec fn std_lane_unary(w:nat,op:StdLaneUnary,a:u64)->Option<u64>{
    if !std_lane_unary_valid(w,op){None}else{Some(lane_encode(w,std_lane_unary_math(w,op,a)))}
}
pub proof fn lemma_std_lane_unary_total(w:nat,op:StdLaneUnary,a:u64)
    requires std_lane_unary_valid(w,op),
    ensures std_lane_unary(w,op,a).is_some(),low_memory_word(std_lane_unary(w,op,a).unwrap(),w)==std_lane_unary(w,op,a).unwrap(),
        std_lane_unary(w,op,a).unwrap() as int==std_lane_unary_math(w,op,a)%lane_modulus(w),
{lemma_lane_encoded(w,std_lane_unary_math(w,op,a));}
pub proof fn lemma_unary_signed_nonmin(w:nat,a:u64)
    requires valid_integer_memory_width(w),lane_signed(w,a)!=wasm_simd_integer::signed_min(w),
    ensures lane_signed(w,std_lane_unary(w,StdLaneUnary::Abs,a).unwrap())==if lane_signed(w,a)<0{-lane_signed(w,a)}else{lane_signed(w,a)},
        lane_signed(w,std_lane_unary(w,StdLaneUnary::Neg,a).unwrap())== -lane_signed(w,a),
{
    lemma_lane_range(w,a);let s=lane_signed(w,a);lemma_signed_encode(w,-s);
    lemma_signed_encode(w,if s<0{-s}else{s});
}
pub proof fn lemma_unary_signed_min_wrap(w:nat,a:u64)
    requires valid_integer_memory_width(w),lane_signed(w,a)==wasm_simd_integer::signed_min(w),
    ensures lane_signed(w,std_lane_unary(w,StdLaneUnary::Abs,a).unwrap())==wasm_simd_integer::signed_min(w),
        lane_signed(w,std_lane_unary(w,StdLaneUnary::Neg,a).unwrap())==wasm_simd_integer::signed_min(w),
{
    let m=lane_modulus(w);let half=m/2;
    assert(m==2*half&&0<half<m);
    lemma_fundamental_div_mod_converse(-half,m,-1,half);lemma_fundamental_div_mod_converse(half,m,0,half);
    assert(lane_encode(w,half)==lane_encode(w,-half));lemma_signed_encode(w,-half);
}
pub proof fn lemma_unary_popcnt_bounds(a:u64)
    ensures std_lane_unary(1,StdLaneUnary::Popcnt,a).unwrap()<=8,
        std_lane_unary(1,StdLaneUnary::Popcnt,0u64)==Some(0u64),
        std_lane_unary(1,StdLaneUnary::Popcnt,255u64)==Some(8u64),
{
    lemma_bit_counts_bound(a,8);
    assert(count_set_bits(0u64,8)==0&&count_set_bits(255u64,8)==8)by(compute_only);
    lemma_unsigned_encode(1,count_set_bits(a,8) as int);lemma_lane_encoded(1,count_set_bits(a,8) as int);
    lemma_fundamental_div_mod_converse(0int,256int,0int,0int);lemma_fundamental_div_mod_converse(8int,256int,0int,8int);
}
pub open spec fn std_lane_avg_unsigned(w:nat,a:u64,b:u64)->Option<u64>{
    if w!=1&&w!=2{None}else{Some(lane_encode(w,(lane_unsigned(w,a)+lane_unsigned(w,b)+1)/2))}
}
pub proof fn lemma_std_avg_unsigned(w:nat,a:u64,b:u64)
    requires w==1||w==2,
    ensures std_lane_avg_unsigned(w,a,b).is_some(),low_memory_word(std_lane_avg_unsigned(w,a,b).unwrap(),w)==std_lane_avg_unsigned(w,a,b).unwrap(),
        std_lane_avg_unsigned(w,a,b)==std_lane_avg_unsigned(w,b,a),
        std_lane_avg_unsigned(w,a,b).unwrap() as int==(lane_unsigned(w,a)+lane_unsigned(w,b)+1)/2,
        lane_unsigned(w,a)+lane_unsigned(w,b)<=2*std_lane_avg_unsigned(w,a,b).unwrap() as int<=lane_unsigned(w,a)+lane_unsigned(w,b)+1,
{
    lemma_lane_range(w,a);lemma_lane_range(w,b);let sum=lane_unsigned(w,a)+lane_unsigned(w,b);let avg=(sum+1)/2;
    assert(0<=avg<lane_modulus(w));lemma_lane_encoded(w,avg);lemma_fundamental_div_mod_converse(avg,lane_modulus(w),0,avg);
    assert(sum<=2*avg<=sum+1);
}
pub open spec fn vec_std_unary(w:nat,op:StdLaneUnary,a:Seq<u8>)->Option<Seq<u8>>{
    if !std_lane_unary_valid(w,op)||!vector_valid(a){None}else{Some(vector_map_words(a,a,w,|x:u64,y:u64|std_lane_unary(w,op,x).unwrap()))}
}
pub open spec fn vec_std_avg(w:nat,a:Seq<u8>,b:Seq<u8>)->Option<Seq<u8>>{
    if (w!=1&&w!=2)||!vector_valid(a)||!vector_valid(b){None}else{Some(vector_map_words(a,b,w,|x:u64,y:u64|std_lane_avg_unsigned(w,x,y).unwrap()))}
}
pub proof fn lemma_vec_std_unary_lane(w:nat,op:StdLaneUnary,a:Seq<u8>,i:nat)
    requires std_lane_unary_valid(w,op),lane_valid(a,w,i),
    ensures vec_std_unary(w,op,a).is_some(),vector_valid(vec_std_unary(w,op,a).unwrap()),
        lane_extract(vec_std_unary(w,op,a).unwrap(),w,i)==std_lane_unary(w,op,lane_extract(a,w,i).unwrap()),
{
    lemma_std_lane_unary_total(w,op,lane_extract(a,w,i).unwrap());
    lemma_vector_map_lane(a,a,w,|x:u64,y:u64|std_lane_unary(w,op,x).unwrap(),i);
}
pub proof fn lemma_vec_std_avg_lane(w:nat,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires w==1||w==2,lane_valid(a,w,i),lane_valid(b,w,i),
    ensures vec_std_avg(w,a,b).is_some(),vector_valid(vec_std_avg(w,a,b).unwrap()),
        lane_extract(vec_std_avg(w,a,b).unwrap(),w,i)==std_lane_avg_unsigned(w,lane_extract(a,w,i).unwrap(),lane_extract(b,w,i).unwrap()),
{
    lemma_std_avg_unsigned(w,lane_extract(a,w,i).unwrap(),lane_extract(b,w,i).unwrap());
    lemma_vector_map_lane(a,b,w,|x:u64,y:u64|std_lane_avg_unsigned(w,x,y).unwrap(),i);
}
pub proof fn lemma_vec_std_unary_total(w:nat,op:StdLaneUnary,a:Seq<u8>)
    requires std_lane_unary_valid(w,op),vector_valid(a),
    ensures vec_std_unary(w,op,a).is_some(),vector_valid(vec_std_unary(w,op,a).unwrap()),
        forall |i:nat|(i+1)*w<=16==>#[trigger] lane_extract(vec_std_unary(w,op,a).unwrap(),w,i)==std_lane_unary(w,op,lane_extract(a,w,i).unwrap()),
{
    lemma_vec_std_unary_lane(w,op,a,0);
    assert forall |i:nat|(i+1)*w<=16 implies #[trigger] lane_extract(vec_std_unary(w,op,a).unwrap(),w,i)==std_lane_unary(w,op,lane_extract(a,w,i).unwrap()) by{lemma_vec_std_unary_lane(w,op,a,i);}
}
pub proof fn lemma_vec_std_avg_total(w:nat,a:Seq<u8>,b:Seq<u8>)
    requires w==1||w==2,vector_valid(a),vector_valid(b),
    ensures vec_std_avg(w,a,b).is_some(),vector_valid(vec_std_avg(w,a,b).unwrap()),
        forall |i:nat|(i+1)*w<=16==>#[trigger] lane_extract(vec_std_avg(w,a,b).unwrap(),w,i)==std_lane_avg_unsigned(w,lane_extract(a,w,i).unwrap(),lane_extract(b,w,i).unwrap()),
{
    lemma_vec_std_avg_lane(w,a,b,0);
    assert forall |i:nat|(i+1)*w<=16 implies #[trigger] lane_extract(vec_std_avg(w,a,b).unwrap(),w,i)==std_lane_avg_unsigned(w,lane_extract(a,w,i).unwrap(),lane_extract(b,w,i).unwrap()) by{lemma_vec_std_avg_lane(w,a,b,i);}
}
}
