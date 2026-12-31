//! Independent SIMD integer lane arithmetic, comparison masks and saturation.
#[path="wasm_simd_bytes.rs"]
pub mod wasm_simd_bytes;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::{lemma_mod_bound,lemma_fundamental_div_mod_converse};
use wasm_simd_bytes::*;
use wasm_simd_bytes::wasm_semantics::*;

verus! {

pub ghost enum LaneBinary {
    Add,Sub,Mul,MinS,MinU,MaxS,MaxU,SatAddS,SatAddU,SatSubS,SatSubU,
    Eq,Ne,LtS,LtU,LeS,LeU,GtS,GtU,GeS,GeU,
}
pub open spec fn lane_modulus(w:nat)->int{
    if w==1{256}else if w==2{65536}else if w==4{4294967296}else{18446744073709551616}
}
pub open spec fn lane_encode(w:nat,n:int)->u64{(n%lane_modulus(w)) as u64}
pub open spec fn lane_signed(w:nat,n:u64)->int{signed_low(n as int,lane_modulus(w))}
pub open spec fn lane_unsigned(w:nat,n:u64)->int{low_memory_word(n,w) as int}
pub open spec fn signed_min(w:nat)->int{-(lane_modulus(w)/2)}
pub open spec fn signed_max(w:nat)->int{lane_modulus(w)/2-1}
pub open spec fn clamp(n:int,lo:int,hi:int)->int{if n<lo{lo}else if n>hi{hi}else{n}}
pub open spec fn compare_mask(w:nat,b:bool)->int{if b{lane_modulus(w)-1}else{0}}
pub open spec fn lane_admitted(w:nat,op:LaneBinary)->bool{
    valid_integer_memory_width(w)&&match op{
       LaneBinary::Mul=>w>=2,
       LaneBinary::MinS|LaneBinary::MinU|LaneBinary::MaxS|LaneBinary::MaxU=>w<8,
       LaneBinary::SatAddS|LaneBinary::SatAddU|LaneBinary::SatSubS|LaneBinary::SatSubU=>w<=2,
       LaneBinary::LtU|LaneBinary::LeU|LaneBinary::GtU|LaneBinary::GeU=>w<8,
       _=>true,
    }
}
pub open spec fn lane_math(w:nat,op:LaneBinary,a:u64,b:u64)->int{
    let x=lane_unsigned(w,a);let y=lane_unsigned(w,b);
    let s=lane_signed(w,a);let t=lane_signed(w,b);
    match op{
       LaneBinary::Add=>x+y,LaneBinary::Sub=>x-y,LaneBinary::Mul=>x*y,
       LaneBinary::MinS=>if s<t{s}else{t},LaneBinary::MaxS=>if s>t{s}else{t},
       LaneBinary::MinU=>if x<y{x}else{y},LaneBinary::MaxU=>if x>y{x}else{y},
       LaneBinary::SatAddS=>clamp(s+t,signed_min(w),signed_max(w)),
       LaneBinary::SatSubS=>clamp(s-t,signed_min(w),signed_max(w)),
       LaneBinary::SatAddU=>clamp(x+y,0,lane_modulus(w)-1),
       LaneBinary::SatSubU=>clamp(x-y,0,lane_modulus(w)-1),
       LaneBinary::Eq=>compare_mask(w,x==y),LaneBinary::Ne=>compare_mask(w,x!=y),
       LaneBinary::LtS=>compare_mask(w,s<t),LaneBinary::LtU=>compare_mask(w,x<y),
       LaneBinary::LeS=>compare_mask(w,s<=t),LaneBinary::LeU=>compare_mask(w,x<=y),
       LaneBinary::GtS=>compare_mask(w,s>t),LaneBinary::GtU=>compare_mask(w,x>y),
       LaneBinary::GeS=>compare_mask(w,s>=t),LaneBinary::GeU=>compare_mask(w,x>=y),
    }
}
pub open spec fn lane_binary(w:nat,op:LaneBinary,a:u64,b:u64)->Option<u64>{
    if !lane_admitted(w,op){None}else{Some(lane_encode(w,lane_math(w,op,a,b)))}
}

pub proof fn lemma_lane_encoded(w:nat,n:int)
    requires valid_integer_memory_width(w),
    ensures 0<=(lane_encode(w,n) as int)<lane_modulus(w),
        low_memory_word(lane_encode(w,n),w)==lane_encode(w,n),
        lane_encode(w,n) as int==n%lane_modulus(w),
{
    let m=lane_modulus(w);lemma_mod_bound(n,m);
    assert(m>0&&m<=18446744073709551616);
    let raw=lane_encode(w,n);assert(raw as int==n%m);
    if w==1{assert(raw<256u64 ==> raw&0xffu64==raw)by(bit_vector);}
    else if w==2{assert(raw<65536u64 ==> raw&0xffffu64==raw)by(bit_vector);}
    else if w==4{assert(raw<4294967296u64 ==> raw&0xffff_ffffu64==raw)by(bit_vector);}
}
pub proof fn lemma_lane_range(w:nat,a:u64)
    requires valid_integer_memory_width(w),
    ensures 0<=lane_unsigned(w,a)<lane_modulus(w),
        signed_min(w)<=lane_signed(w,a)<=signed_max(w),
        lane_unsigned(w,a)==(a as int)%lane_modulus(w),
{
    if w==1{
        assert((a&0xffu64)==a%256u64)by(bit_vector);
        assert((a as int)%256==(a%256u64) as int);
    }else if w==2{
        assert((a&0xffffu64)==a%65536u64)by(bit_vector);
        assert((a as int)%65536==(a%65536u64) as int);
    }else if w==4{
        assert((a&0xffff_ffffu64)==a%4294967296u64)by(bit_vector);
        assert((a as int)%4294967296==(a%4294967296u64) as int);
    }else{assert((a as int)%18446744073709551616==a as int);}
}
pub proof fn lemma_lane_binary_range(w:nat,op:LaneBinary,a:u64,b:u64)
    requires lane_admitted(w,op),
    ensures lane_binary(w,op,a,b).is_some(),low_memory_word(lane_binary(w,op,a,b).unwrap(),w)==lane_binary(w,op,a,b).unwrap(),
        (lane_binary(w,op,a,b).unwrap() as int)<lane_modulus(w),
{
    lemma_lane_encoded(w,lane_math(w,op,a,b));
}

pub proof fn lemma_lane_comparison_masks(w:nat,a:u64,b:u64)
    requires valid_integer_memory_width(w),
    ensures lane_binary(w,LaneBinary::Eq,a,b)==Some(if lane_unsigned(w,a)==lane_unsigned(w,b){(lane_modulus(w)-1) as u64}else{0u64}),
        lane_binary(w,LaneBinary::LtS,a,b)==Some(if lane_signed(w,a)<lane_signed(w,b){(lane_modulus(w)-1) as u64}else{0u64}),
{
    let m=lane_modulus(w);lemma_mod_bound(m-1,m);lemma_mod_bound(0,m);
    assert((m-1)%m==m-1&&0int%m==0);
}
pub proof fn lemma_lane_saturation(w:nat,a:u64,b:u64)
    requires w==1||w==2,
    ensures lane_signed(w,lane_binary(w,LaneBinary::SatAddS,a,b).unwrap())==clamp(lane_signed(w,a)+lane_signed(w,b),signed_min(w),signed_max(w)),
        lane_signed(w,lane_binary(w,LaneBinary::SatSubS,a,b).unwrap())==clamp(lane_signed(w,a)-lane_signed(w,b),signed_min(w),signed_max(w)),
        lane_unsigned(w,lane_binary(w,LaneBinary::SatAddU,a,b).unwrap())==clamp(lane_unsigned(w,a)+lane_unsigned(w,b),0,lane_modulus(w)-1),
        lane_unsigned(w,lane_binary(w,LaneBinary::SatSubU,a,b).unwrap())==clamp(lane_unsigned(w,a)-lane_unsigned(w,b),0,lane_modulus(w)-1),
{
    lemma_lane_range(w,a);lemma_lane_range(w,b);
    let p=lane_math(w,LaneBinary::SatAddS,a,b);let q=lane_math(w,LaneBinary::SatSubS,a,b);
    let r=lane_math(w,LaneBinary::SatAddU,a,b);let t=lane_math(w,LaneBinary::SatSubU,a,b);
    lemma_lane_encoded(w,p);lemma_lane_encoded(w,q);lemma_lane_encoded(w,r);lemma_lane_encoded(w,t);
    lemma_lane_range(w,lane_encode(w,p));lemma_lane_range(w,lane_encode(w,q));
    lemma_lane_range(w,lane_encode(w,r));lemma_lane_range(w,lane_encode(w,t));
    lemma_signed_encode(w,p);lemma_signed_encode(w,q);
    lemma_unsigned_encode(w,r);lemma_unsigned_encode(w,t);
}
pub proof fn lemma_signed_encode(w:nat,raw:int)
    requires valid_integer_memory_width(w),signed_min(w)<=raw<=signed_max(w),
    ensures lane_signed(w,lane_encode(w,raw))==raw,
{
    let m=lane_modulus(w);let r=lane_encode(w,raw);
    lemma_lane_encoded(w,raw);
    if raw<0{lemma_fundamental_div_mod_converse(raw,m,-1,raw+m);}
    else{lemma_fundamental_div_mod_converse(raw,m,0,raw);}
    lemma_lane_range(w,r);
}
pub proof fn lemma_unsigned_encode(w:nat,raw:int)
    requires valid_integer_memory_width(w),0<=raw<lane_modulus(w),
    ensures lane_unsigned(w,lane_encode(w,raw))==raw,
{
    lemma_fundamental_div_mod_converse(raw,lane_modulus(w),0,raw);lemma_lane_encoded(w,raw);
}

// General lane map has no knowledge of arithmetic/compare operations.
// Keeping its proof parametric avoids unfolding every operation at every byte.
pub open spec fn vector_map_words(a:Seq<u8>,b:Seq<u8>,w:nat,f:spec_fn(u64,u64)->u64)->Seq<u8>{
    Seq::new(16,|j:int|{
        let i=((j as nat)/w) as nat;let k=((j as nat)%w) as nat;
        word_byte(f(lane_extract(a,w,i).unwrap(),lane_extract(b,w,i).unwrap()),k)
    })
}
pub proof fn lemma_vector_map_lane(a:Seq<u8>,b:Seq<u8>,w:nat,f:spec_fn(u64,u64)->u64,i:nat)
    requires lane_valid(a,w,i),lane_valid(b,w,i),
    ensures vector_valid(vector_map_words(a,b,w,f)),
        lane_extract(vector_map_words(a,b,w,f),w,i)==Some(low_memory_word(f(lane_extract(a,w,i).unwrap(),lane_extract(b,w,i).unwrap()),w)),
{
    let out=vector_map_words(a,b,w,f);
    let start=i*w;assert(i*w+w==(i+1)*w)by(nonlinear_arith);
    let x=lane_extract(a,w,i).unwrap();let y=lane_extract(b,w,i).unwrap();
    let n=f(x,y);let zeros=Seq::new(16,|j:int|0u8);let wrote=store_le_width(zeros,start,w,n).unwrap();
    lemma_le_width_roundtrip(zeros,start,w,n);
    assert forall |j:nat| start<=j<start+w implies out[j as int]==#[trigger] wrote[j as int] by{
        let k=(j-start) as nat;
        lemma_fundamental_div_mod_converse(j as int,w as int,i as int,k as int);
        assert(out[j as int]==word_byte(n,k));
    }
    lemma_load_equal_range(out,wrote,start,w);
}
pub open spec fn vector_lane_binary(a:Seq<u8>,b:Seq<u8>,w:nat,op:LaneBinary)->Option<Seq<u8>>{
    if !vector_valid(a)||!vector_valid(b)||!lane_admitted(w,op){None}else{
        Some(vector_map_words(a,b,w,|x:u64,y:u64|lane_binary(w,op,x,y).unwrap()))
    }
}
pub proof fn lemma_vector_lane_binary(a:Seq<u8>,b:Seq<u8>,w:nat,op:LaneBinary,i:nat)
    requires lane_valid(a,w,i),lane_valid(b,w,i),lane_admitted(w,op),
    ensures vector_lane_binary(a,b,w,op).is_some(),vector_valid(vector_lane_binary(a,b,w,op).unwrap()),
        lane_extract(vector_lane_binary(a,b,w,op).unwrap(),w,i)==lane_binary(w,op,lane_extract(a,w,i).unwrap(),lane_extract(b,w,i).unwrap()),
{
    let x=lane_extract(a,w,i).unwrap();let y=lane_extract(b,w,i).unwrap();
    lemma_vector_map_lane(a,b,w,|x:u64,y:u64|lane_binary(w,op,x,y).unwrap(),i);
    lemma_lane_binary_range(w,op,x,y);
}

#[verifier::opaque]
pub open spec fn vector_binary_step(s:SimdFrame,w:nat,op:LaneBinary)->SimdTransition{
    let len=s.stack.len();
    if len<2{SimdTransition::Invalid}else{
        match(s.stack[(len-2) as int],s.stack.last()){
            (SimdOperand::Vector(a),SimdOperand::Vector(b))=>match vector_lane_binary(a,b,w,op){
                Some(v)=>SimdTransition::Next(simd_advance(s,s.stack.subrange(0,(len-2) as int).push(SimdOperand::Vector(v)))),
                None=>SimdTransition::Invalid,
            },_=>SimdTransition::Invalid
        }
    }
}
pub proof fn lemma_vector_binary_step(s:SimdFrame,a:Seq<u8>,b:Seq<u8>,w:nat,op:LaneBinary)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(a),s.stack.last()==SimdOperand::Vector(b),
        vector_valid(a),vector_valid(b),lane_admitted(w,op),
    ensures vector_binary_step(s,w,op)==SimdTransition::Next(simd_advance(s,s.stack.subrange(0,(s.stack.len()-2) as int)
        .push(SimdOperand::Vector(vector_lane_binary(a,b,w,op).unwrap())))),
{
    reveal(vector_binary_step);
}
}
