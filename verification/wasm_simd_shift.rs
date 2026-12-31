//! Independent SIMD integer lane shifts. A scalar i32 count is masked
//! per lane width; right signed fills that lane, never another lane.
#[path="wasm_simd_integer.rs"]
pub mod wasm_simd_integer;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse;
use wasm_simd_integer::*;
use wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub ghost enum LaneShift{Left,RightS,RightU}
pub open spec fn lane_bits(w:nat)->u32{(8*w) as u32}
pub open spec fn lane_count_shift(w:nat,count:u32)->u64{(count&((lane_bits(w)-1) as u32)) as u64}
pub open spec fn lane_shift(w:nat,op:LaneShift,a:u64,count:u32)->Option<u64>{
    if !valid_integer_memory_width(w){None}else{
        let x=low_memory_word(a,w);let n=lane_count_shift(w,count);
        let mask=(lane_modulus(w)-1) as u64;
        Some(match op{
            LaneShift::Left=>low_memory_word(x<<n,w),
            LaneShift::RightU=>x>>n,
            LaneShift::RightS=>if n==0||(x as int)<lane_modulus(w)/2{x>>n}
                else{low_memory_word((x>>n)|(mask<<((lane_bits(w) as int-n as int) as u64)),w)},
        })
    }
}
pub proof fn lemma_lane_shift_count(w:nat,count:u32)
    requires valid_integer_memory_width(w),
    ensures lane_count_shift(w,count)<lane_bits(w) as u64,
        lane_count_shift(w,count)==(count%lane_bits(w)) as u64,
{
    if w==1{assert((count&7u32)<8u32&&(count&7u32)==count%8u32)by(bit_vector);}
    else if w==2{assert((count&15u32)<16u32&&(count&15u32)==count%16u32)by(bit_vector);}
    else if w==4{assert((count&31u32)<32u32&&(count&31u32)==count%32u32)by(bit_vector);}
    else{assert((count&63u32)<64u32&&(count&63u32)==count%64u32)by(bit_vector);}
}
pub proof fn lemma_low_word_idempotent(a:u64,w:nat)
    requires valid_integer_memory_width(w),
    ensures low_memory_word(low_memory_word(a,w),w)==low_memory_word(a,w),
{
    if w==1{assert((a&0xffu64)&0xffu64==a&0xffu64)by(bit_vector);}
    else if w==2{assert((a&0xffffu64)&0xffffu64==a&0xffffu64)by(bit_vector);}
    else if w==4{assert((a&0xffff_ffffu64)&0xffff_ffffu64==a&0xffff_ffffu64)by(bit_vector);}
}
pub proof fn lemma_lane_shift_range(w:nat,op:LaneShift,a:u64,count:u32)
    requires valid_integer_memory_width(w),
    ensures lane_shift(w,op,a,count).is_some(),low_memory_word(lane_shift(w,op,a,count).unwrap(),w)==lane_shift(w,op,a,count).unwrap(),
{
    lemma_lane_shift_count(w,count);lemma_lane_range(w,a);
    let x=low_memory_word(a,w);let n=lane_count_shift(w,count);let m=(lane_modulus(w)-1) as u64;
    if op==LaneShift::Left{lemma_low_word_idempotent(x<<n,w);}
    else if op==LaneShift::RightS&&n!=0&&(x as int)>=lane_modulus(w)/2{
        lemma_low_word_idempotent((x>>n)|(m<<((lane_bits(w) as int-n as int) as u64)),w);
    }else{
        assert(n<64u64 ==> (x>>n)<=x)by(bit_vector);
        let y=x>>n;
        if w==1{assert(y<256u64 ==> y&0xffu64==y)by(bit_vector);}
        else if w==2{assert(y<65536u64 ==> y&0xffffu64==y)by(bit_vector);}
        else if w==4{assert(y<4294967296u64 ==> y&0xffff_ffffu64==y)by(bit_vector);}
    }
}
pub proof fn lemma_lane_shift_zero(w:nat,op:LaneShift,a:u64,count:u32)
    requires valid_integer_memory_width(w),
    ensures lane_count_shift(w,count)==0 ==> lane_shift(w,op,a,count)==Some(low_memory_word(a,w)),
        lane_shift(w,op,0,count)==Some(0),
{
    lemma_low_word_idempotent(a,w);lemma_lane_shift_count(w,count);
    let x=low_memory_word(a,w);let n=lane_count_shift(w,count);
    assert(x<<0u64==x&&x>>0u64==x&&0u64<<n==0u64&&0u64>>n==0u64)by(bit_vector);
    assert((0u64&0xffu64)==0u64&&(0u64&0xffffu64)==0u64&&(0u64&0xffff_ffffu64)==0u64)by(bit_vector);
    assert(low_memory_word(0,w)==0&&lane_modulus(w)/2>0);
    assert(lane_shift(w,op,0,count)==Some(0));
}
pub proof fn lemma_lane_shift_examples()
    ensures lane_shift(1,LaneShift::RightS,0x80,1)==Some(0xc0u64),
        lane_shift(1,LaneShift::RightU,0x80,1)==Some(0x40u64),
        lane_shift(2,LaneShift::RightS,0x8000,1)==Some(0xc000u64),
        lane_shift(2,LaneShift::RightU,0x8000,1)==Some(0x4000u64),
        lane_shift(8,LaneShift::RightS,0x8000_0000_0000_0000,1)==Some(0xc000_0000_0000_0000u64),
{
    assert(lane_shift(1,LaneShift::RightS,0x80,1)==Some(0xc0u64))by(compute_only);
    assert(lane_shift(1,LaneShift::RightU,0x80,1)==Some(0x40u64))by(compute_only);
    assert(lane_shift(2,LaneShift::RightS,0x8000,1)==Some(0xc000u64))by(compute_only);
    assert(lane_shift(2,LaneShift::RightU,0x8000,1)==Some(0x4000u64))by(compute_only);
    assert(lane_shift(8,LaneShift::RightS,0x8000_0000_0000_0000,1)==Some(0xc000_0000_0000_0000u64))by(compute_only);
}
pub open spec fn vector_lane_shift(a:Seq<u8>,w:nat,op:LaneShift,count:u32)->Option<Seq<u8>>{
    if !vector_valid(a)||!valid_integer_memory_width(w){None}else{
        Some(Seq::new(16,|j:int|{
            let i=((j as nat)/w) as nat;let k=((j as nat)%w) as nat;
            word_byte(lane_shift(w,op,lane_extract(a,w,i).unwrap(),count).unwrap(),k)
        }))
    }
}
pub proof fn lemma_vector_lane_shift(a:Seq<u8>,w:nat,op:LaneShift,count:u32,i:nat)
    requires lane_valid(a,w,i),
    ensures vector_lane_shift(a,w,op,count).is_some(),vector_valid(vector_lane_shift(a,w,op,count).unwrap()),
        lane_extract(vector_lane_shift(a,w,op,count).unwrap(),w,i)==lane_shift(w,op,lane_extract(a,w,i).unwrap(),count),
{
    let out=vector_lane_shift(a,w,op,count).unwrap();let start=i*w;
    assert(i*w+w==(i+1)*w)by(nonlinear_arith);
    let x=lane_extract(a,w,i).unwrap();let n=lane_shift(w,op,x,count).unwrap();
    lemma_lane_shift_range(w,op,x,count);
    let zeros=Seq::new(16,|j:int|0u8);let wrote=store_le_width(zeros,start,w,n).unwrap();
    lemma_le_width_roundtrip(zeros,start,w,n);
    assert forall |j:nat| start<=j<start+w implies out[j as int]==#[trigger] wrote[j as int] by{
        let k=(j-start) as nat;
        lemma_fundamental_div_mod_converse(j as int,w as int,i as int,k as int);
        assert(out[j as int]==word_byte(n,k));
    }
    lemma_load_equal_range(out,wrote,start,w);
}
#[verifier::opaque]
pub open spec fn simd_shift_step(s:SimdFrame,w:nat,op:LaneShift)->SimdTransition{
    let len=s.stack.len();
    if len<2{SimdTransition::Invalid}else{
        match(s.stack[(len-2) as int],s.stack.last()){
            (SimdOperand::Vector(a),SimdOperand::Int(Value::I32(count)))=>match vector_lane_shift(a,w,op,count){
                Some(v)=>SimdTransition::Next(simd_advance(s,s.stack.subrange(0,(len-2) as int).push(SimdOperand::Vector(v)))),
                None=>SimdTransition::Invalid,
            },_=>SimdTransition::Invalid
        }
    }
}
pub proof fn lemma_shift_step(s:SimdFrame,a:Seq<u8>,w:nat,op:LaneShift,count:u32)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(a),s.stack.last()==SimdOperand::Int(Value::I32(count)),
        vector_valid(a),valid_integer_memory_width(w),
    ensures simd_shift_step(s,w,op)==SimdTransition::Next(simd_advance(s,s.stack.subrange(0,(s.stack.len()-2) as int)
        .push(SimdOperand::Vector(vector_lane_shift(a,w,op,count).unwrap())))),
{
    reveal(simd_shift_step);
}
}
