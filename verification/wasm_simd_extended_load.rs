//! Independent v128.load8x8_s/u, load16x4_s/u, load32x2_s/u semantics.
#[path="wasm_simd_memory.rs"]
pub mod wasm_simd_memory;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod_converse,lemma_mod_bound};
use wasm_simd_memory::*;
use wasm_simd_memory::wasm_simd_bytes::*;
use wasm_simd_memory::wasm_simd_bytes::wasm_semantics::*;
verus! {

pub open spec fn extend_width_valid(w:nat)->bool{w==1||w==2||w==4}
pub open spec fn extend_modulus(w:nat)->int{
    if w==1{256}else if w==2{65536}else if w==4{4294967296}else{18446744073709551616}
}
pub open spec fn extend_lane(w:nat,signed:bool,raw:u64)->u64{
    if signed{(signed_low(raw as int,extend_modulus(w))%extend_modulus(2*w)) as u64}
    else{low_memory_word(raw,w)}
}
pub proof fn lemma_extend_lane_range(w:nat,signed:bool,raw:u64)
    requires extend_width_valid(w),
    ensures low_memory_word(extend_lane(w,signed,raw),2*w)==extend_lane(w,signed,raw),
{
    let m=extend_modulus(w);let m2=extend_modulus(2*w);let q=extend_lane(w,signed,raw);
    if signed{lemma_mod_bound(signed_low(raw as int,m),m2);}
    if w==1{
        assert((raw&0xffu64)<256u64)by(bit_vector);
        assert(q<65536u64 ==> q&0xffffu64==q)by(bit_vector);
    }else if w==2{
        assert((raw&0xffffu64)<65536u64)by(bit_vector);
        assert(q<4294967296u64 ==> q&0xffff_ffffu64==q)by(bit_vector);
    }
}
pub open spec fn extended_load_vector(bytes:Seq<u8>,ea:nat,w:nat,signed:bool)->Option<Seq<u8>>{
    if !extend_width_valid(w)||ea+8>bytes.len(){None}
    else{Some(Seq::new(16,|j:int|{
        let i=((j as nat)/(2*w)) as nat;let k=((j as nat)%(2*w)) as nat;
        let raw=load_le_width(bytes,ea+i*w,w).unwrap();
        word_byte(extend_lane(w,signed,raw),k)
    }))}
}
pub proof fn lemma_extended_load_lane(bytes:Seq<u8>,ea:nat,w:nat,signed:bool,i:nat)
    requires extend_width_valid(w),ea+8<=bytes.len(),(i+1)*(2*w)<=16,
    ensures extended_load_vector(bytes,ea,w,signed).is_some(),
        vector_valid(extended_load_vector(bytes,ea,w,signed).unwrap()),
        lane_extract(extended_load_vector(bytes,ea,w,signed).unwrap(),2*w,i)
            ==Some(extend_lane(w,signed,load_le_width(bytes,ea+i*w,w).unwrap())),
{
    let dst=2*w;let start=i*dst;assert(i*dst+dst==(i+1)*dst)by(nonlinear_arith);
    assert((i+1)*w<=8)by(nonlinear_arith)requires (i+1)*(2*w)<=16;
    assert(i*w+w==(i+1)*w)by(nonlinear_arith);
    assert(ea+i*w+w<=bytes.len());
    let raw=load_le_width(bytes,ea+i*w,w).unwrap();let n=extend_lane(w,signed,raw);
    lemma_extend_lane_range(w,signed,raw);
    let out=extended_load_vector(bytes,ea,w,signed).unwrap();
    let z=Seq::new(16,|j:int|0u8);let wrote=store_le_width(z,start,dst,n).unwrap();
    lemma_le_width_roundtrip(z,start,dst,n);
    assert forall |j:nat| start<=j<start+dst implies out[j as int]==#[trigger] wrote[j as int] by{
        let k=(j-start) as nat;
        lemma_fundamental_div_mod_converse(j as int,dst as int,i as int,k as int);
        assert(out[j as int]==word_byte(n,k));
    }
    lemma_load_equal_range(out,wrote,start,dst);
}

#[verifier::opaque]
pub open spec fn simd_extended_load_step(s:SimdFrame,arg:MemArg,w:nat,signed:bool)->SimdMemTransition{
    if !extend_width_valid(w){SimdMemTransition::Invalid}else{
        // Single-address operand and resolved memory identity decoding equal
        // full load, but range is exactly 8 bytes, not 16.
        match decode_simd_mem(s,arg,SimdMemMode::Load128){
            None=>SimdMemTransition::Invalid,
            Some(input)=>{
                let ea=input.base+arg.offset;let bytes=s.store.memories[arg.memory as int];
                match extended_load_vector(bytes,ea,w,signed){
                    Some(v)=>SimdMemTransition::Next(simd_advance(s,input.prefix.push(SimdOperand::Vector(v)))),
                    None=>SimdMemTransition::Trap(TrapKind::MemoryOutOfBounds,s.store),
                }
            }
        }
    }
}
pub proof fn lemma_extended_load_step(s:SimdFrame,arg:MemArg,w:nat,signed:bool,input:SimdMemInputs)
    requires extend_width_valid(w),decode_simd_mem(s,arg,SimdMemMode::Load128)==Some(input),
    ensures simd_extended_load_step(s,arg,w,signed)==if input.base+arg.offset+8>s.store.memories[arg.memory as int].len(){
        SimdMemTransition::Trap(TrapKind::MemoryOutOfBounds,s.store)
    }else{
        SimdMemTransition::Next(simd_advance(s,input.prefix.push(SimdOperand::Vector(extended_load_vector(
            s.store.memories[arg.memory as int],input.base+arg.offset,w,signed).unwrap()))))
    },
{reveal(simd_extended_load_step);}
pub proof fn lemma_extended_lane_examples()
    ensures extend_lane(1,true,0x80)==0xff80u64,extend_lane(1,false,0x80)==0x80u64,
        extend_lane(2,true,0x8000)==0xffff8000u64,extend_lane(2,false,0x8000)==0x8000u64,
        extend_lane(4,true,0x8000_0000)==0xffff_ffff_8000_0000u64,
        extend_lane(4,false,0x8000_0000)==0x8000_0000u64,
{
    assert(extend_lane(1,true,0x80)==0xff80u64)by(compute_only);
    assert(extend_lane(1,false,0x80)==0x80u64)by(compute_only);
    assert(extend_lane(2,true,0x8000)==0xffff8000u64)by(compute_only);
    assert(extend_lane(2,false,0x8000)==0x8000u64)by(compute_only);
    assert(extend_lane(4,true,0x8000_0000)==0xffff_ffff_8000_0000u64)by(compute_only);
    assert(extend_lane(4,false,0x8000_0000)==0x8000_0000u64)by(compute_only);
}
}
