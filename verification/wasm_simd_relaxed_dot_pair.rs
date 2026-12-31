//! Independent Wasm 3.0 i16x8.relaxed_dot_i8x16_i7x16_s source math.
//! Alternate R_idot simultaneously changes RHS extension from signed to
//! unsigned and pair accumulation from wrapping to signed saturation.
//! Model all raw input bytes, not only the common nonnegative RHS domain.
#[path="wasm_simd_relaxed_q15.rs"]
pub mod wasm_simd_relaxed_q15;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse;
use wasm_simd_relaxed_q15::*;
use wasm_simd_relaxed_q15::wasm_simd_integer::*;
use wasm_simd_relaxed_q15::wasm_simd_integer::{signed_min,signed_max};
use wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub open spec fn dot_rhs(alt:bool,x:u8)->int{if alt{x as int}else{lane_signed(1,x as u64)}}
pub open spec fn dot8_product(alt:bool,a:u8,b:u8)->int{lane_signed(1,a as u64)*dot_rhs(alt,b)}
pub open spec fn dot8_pair_sum(alt:bool,a0:u8,a1:u8,b0:u8,b1:u8)->int{dot8_product(alt,a0,b0)+dot8_product(alt,a1,b1)}
pub open spec fn dot8_pair_word(w:nat,alt:bool,a0:u8,a1:u8,b0:u8,b1:u8)->u64{
    let n=dot8_pair_sum(alt,a0,a1,b0,b1);
    lane_encode(w,if alt{clamp(n,signed_min(w),signed_max(w))}else{n})
}
pub proof fn lemma_dot8_product_bounds(alt:bool,a:u8,b:u8)
    ensures -32640<=dot8_product(alt,a,b)<=32640,
        !alt==>-16256<=dot8_product(alt,a,b)<=16384,
        b<128==>dot8_product(alt,a,b)==dot8_product(false,a,b)&&-16256<=dot8_product(alt,a,b)<=16129,
{
    let x=lane_signed(1,a as u64);let y=dot_rhs(alt,b);let p=dot8_product(alt,a,b);
    lemma_lane_range(1,a as u64);lemma_lane_range(1,b as u64);assert(-128<=x<=127&&-128<=y<=255);
    if x>=0&&y>=0{assert(0<=p<=127*255)by(nonlinear_arith)requires p==x*y,0<=x<=127,0<=y<=255;}
    else if x<0&&y<0{assert(0<=p<=128*128)by(nonlinear_arith)requires p==x*y,-128<=x<0,-128<=y<0;}
    else if x<0{assert(-128*255<=p<=0)by(nonlinear_arith)requires p==x*y,-128<=x<0,0<=y<=255;}
    else{assert(-128*127<=p<=0)by(nonlinear_arith)requires p==x*y,0<=x<=127,-128<=y<0;}
    if !alt{
        assert(-128<=y<=127);
        if x>=0&&y>=0{assert(p<=127*127)by(nonlinear_arith)requires p==x*y,0<=x<=127,0<=y<=127;}
        else if x<0&&y>=0{assert(p>=-128*127)by(nonlinear_arith)requires p==x*y,-128<=x<0,0<=y<=127;}
    }
    if b<128{
        assert((b as int)%256==b as int);assert(lane_signed(1,b as u64)==b as int);assert(y==b as int);
        if x>=0{assert(0<=p<=127*127)by(nonlinear_arith)requires p==x*y,0<=x<=127,0<=y<=127;}
        else{assert(-128*127<=p<=0)by(nonlinear_arith)requires p==x*y,-128<=x<0,0<=y<=127;}
    }
}
pub proof fn lemma_dot8_pair_bounds(w:nat,alt:bool,a0:u8,a1:u8,b0:u8,b1:u8)
    requires w==2||w==4,
    ensures low_memory_word(dot8_pair_word(w,alt,a0,a1,b0,b1),w)==dot8_pair_word(w,alt,a0,a1,b0,b1),
        w==4==>lane_signed(w,dot8_pair_word(w,alt,a0,a1,b0,b1))==dot8_pair_sum(alt,a0,a1,b0,b1),
        b0<128&&b1<128==>lane_signed(w,dot8_pair_word(w,alt,a0,a1,b0,b1))==dot8_pair_sum(false,a0,a1,b0,b1),
{
    lemma_dot8_product_bounds(alt,a0,b0);lemma_dot8_product_bounds(alt,a1,b1);
    let n=dot8_pair_sum(alt,a0,a1,b0,b1);lemma_lane_encoded(w,if alt{clamp(n,signed_min(w),signed_max(w))}else{n});
    if w==4||b0<128&&b1<128{
        assert(signed_min(w)<=n<=signed_max(w));lemma_signed_encode(w,n);
    }
}
pub proof fn lemma_dot8_pair_common_domain(a0:u8,a1:u8,b0:u8,b1:u8)
    requires b0<128,b1<128,
    ensures dot8_pair_word(2,false,a0,a1,b0,b1)==dot8_pair_word(2,true,a0,a1,b0,b1),
        lane_signed(2,dot8_pair_word(2,false,a0,a1,b0,b1))==lane_signed(4,dot8_pair_word(4,true,a0,a1,b0,b1)),
        lane_signed(2,dot8_pair_word(2,true,a0,a1,b0,b1))==lane_signed(4,dot8_pair_word(4,false,a0,a1,b0,b1)),
{
    lemma_dot8_product_bounds(false,a0,b0);lemma_dot8_product_bounds(false,a1,b1);
    lemma_dot8_product_bounds(true,a0,b0);lemma_dot8_product_bounds(true,a1,b1);
    lemma_dot8_pair_bounds(2,false,a0,a1,b0,b1);lemma_dot8_pair_bounds(2,true,a0,a1,b0,b1);
    lemma_dot8_pair_bounds(4,false,a0,a1,b0,b1);lemma_dot8_pair_bounds(4,true,a0,a1,b0,b1);
    assert(-32768<=dot8_pair_sum(true,a0,a1,b0,b1)<=32767);
}
pub open spec fn pack_int_words(w:nat,f:spec_fn(nat)->u64)->Seq<u8>{
    Seq::new(16,|j:int|word_byte(f((j as nat)/w),(j as nat)%w))
}
pub proof fn lemma_pack_int_word(w:nat,f:spec_fn(nat)->u64,i:nat)
    requires valid_integer_memory_width(w),(i+1)*w<=16,
    ensures vector_valid(pack_int_words(w,f)),lane_extract(pack_int_words(w,f),w,i)==Some(low_memory_word(f(i),w)),
{
    let start=i*w;assert(start+w==(i+1)*w)by(nonlinear_arith)requires start==i*w;
    let z=Seq::new(16,|j:int|0u8);let n=f(i);let wrote=store_le_width(z,start,w,n).unwrap();let out=pack_int_words(w,f);
    lemma_le_width_roundtrip(z,start,w,n);
    assert forall |j:nat|start<=j<start+w implies out[j as int]==#[trigger] wrote[j as int] by{
        let k=(j-start) as nat;lemma_fundamental_div_mod_converse(j as int,w as int,i as int,k as int);
        assert(out[j as int]==word_byte(n,k));
    }
    lemma_load_equal_range(out,wrote,start,w);
}
pub open spec fn vec_dot8_pair(deterministic:bool,alternate:bool,a:Seq<u8>,b:Seq<u8>)->Option<Seq<u8>>{
    if !vector_valid(a)||!vector_valid(b){None}else{Some(pack_int_words(2,|i:nat|dot8_pair_word(2,!deterministic&&alternate,a[(2*i) as int],a[(2*i+1) as int],b[(2*i) as int],b[(2*i+1) as int])))}
}
pub open spec fn vec_dot8_pair_allowed(deterministic:bool,alternate:bool,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)->bool{
    vector_valid(a)&&vector_valid(b)&&vector_valid(out)&&forall |i:nat|i<8==>
        #[trigger] lane_extract(out,2,i)==Some(dot8_pair_word(2,!deterministic&&alternate,a[(2*i) as int],a[(2*i+1) as int],b[(2*i) as int],b[(2*i+1) as int]))
}
pub proof fn lemma_vec_dot8_pair_lane(deterministic:bool,alternate:bool,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires vector_valid(a),vector_valid(b),i<8,
    ensures vec_dot8_pair(deterministic,alternate,a,b).is_some(),vector_valid(vec_dot8_pair(deterministic,alternate,a,b).unwrap()),
        lane_extract(vec_dot8_pair(deterministic,alternate,a,b).unwrap(),2,i)==Some(dot8_pair_word(2,!deterministic&&alternate,a[(2*i) as int],a[(2*i+1) as int],b[(2*i) as int],b[(2*i+1) as int])),
{
    let r=!deterministic&&alternate;lemma_dot8_pair_bounds(2,r,a[(2*i) as int],a[(2*i+1) as int],b[(2*i) as int],b[(2*i+1) as int]);
    lemma_pack_int_word(2,|j:nat|dot8_pair_word(2,r,a[(2*j) as int],a[(2*j+1) as int],b[(2*j) as int],b[(2*j+1) as int]),i);
}
pub proof fn lemma_vec_dot8_pair_total_unique(deterministic:bool,alternate:bool,a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),
    ensures vec_dot8_pair_allowed(deterministic,alternate,a,b,vec_dot8_pair(deterministic,alternate,a,b).unwrap()),
        forall |out:Seq<u8>| #[trigger] vec_dot8_pair_allowed(deterministic,alternate,a,b,out)==>Some(out)==vec_dot8_pair(deterministic,alternate,a,b),
{
    let z=vec_dot8_pair(deterministic,alternate,a,b).unwrap();let r=!deterministic&&alternate;
    lemma_vec_dot8_pair_lane(deterministic,alternate,a,b,0);
    assert forall |i:nat|i<8 implies #[trigger] lane_extract(z,2,i)==Some(dot8_pair_word(2,r,a[(2*i) as int],a[(2*i+1) as int],b[(2*i) as int],b[(2*i+1) as int])) by{lemma_vec_dot8_pair_lane(deterministic,alternate,a,b,i);}
    assert forall |out:Seq<u8>| #[trigger] vec_dot8_pair_allowed(deterministic,alternate,a,b,out) implies Some(out)==vec_dot8_pair(deterministic,alternate,a,b) by{
        assert forall |i:nat|i<8 implies lane_extract(out,2,i)==#[trigger] lane_extract(z,2,i) by{
            assert(lane_extract(out,2,i)==Some(dot8_pair_word(2,r,a[(2*i) as int],a[(2*i+1) as int],b[(2*i) as int],b[(2*i+1) as int])));
        }
        lemma_i16_vector_extensionality(out,z);
    }
}
pub proof fn lemma_vec_dot8_pair_common_domain(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),forall |j:int|0<=j<16==>#[trigger] b[j]<128,
    ensures vec_dot8_pair(false,true,a,b)==vec_dot8_pair(false,false,a,b),
{
    let x=vec_dot8_pair(false,true,a,b).unwrap();let y=vec_dot8_pair(false,false,a,b).unwrap();
    lemma_vec_dot8_pair_lane(false,true,a,b,0);lemma_vec_dot8_pair_lane(false,false,a,b,0);
    assert forall |i:nat|i<8 implies lane_extract(x,2,i)==#[trigger] lane_extract(y,2,i) by{
        assert(b[(2*i) as int]<128&&b[(2*i+1) as int]<128);
        lemma_dot8_pair_common_domain(a[(2*i) as int],a[(2*i+1) as int],b[(2*i) as int],b[(2*i+1) as int]);
        lemma_vec_dot8_pair_lane(false,true,a,b,i);lemma_vec_dot8_pair_lane(false,false,a,b,i);
    }
    lemma_i16_vector_extensionality(x,y);
}
pub proof fn lemma_vec_dot8_pair_signed_unsigned_differs()
    ensures vec_dot8_pair(false,true,Seq::new(16,|i:int|1u8),Seq::new(16,|i:int|255u8))!=
        vec_dot8_pair(false,false,Seq::new(16,|i:int|1u8),Seq::new(16,|i:int|255u8)),
{
    let a=Seq::new(16,|i:int|1u8);let b=Seq::new(16,|i:int|255u8);
    lemma_signed_encode(1,1);lemma_signed_encode(1,-1);lemma_lane_encoded(1,-1);
    assert(lane_encode(1,1)==1u64&&lane_encode(1,-1)==255u64);assert(lane_signed(1,1)==1&&lane_signed(1,255)==-1);
    assert(dot8_pair_sum(false,1,1,255,255)==-2&&dot8_pair_sum(true,1,1,255,255)==510);
    lemma_signed_encode(2,-2);lemma_signed_encode(2,510);assert(dot8_pair_word(2,false,1,1,255,255)!=dot8_pair_word(2,true,1,1,255,255));
    lemma_vec_dot8_pair_lane(false,true,a,b,0);lemma_vec_dot8_pair_lane(false,false,a,b,0);
}
}
