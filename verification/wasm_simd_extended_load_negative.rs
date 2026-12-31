//! Incorrect sign-extension and 8-byte SIMD extending load source contracts.
mod wasm_simd_extended_load;
use vstd::prelude::*;
use wasm_simd_extended_load::*;
use wasm_simd_extended_load::wasm_simd_memory::*;
use wasm_simd_extended_load::wasm_simd_memory::wasm_simd_bytes::*;
use wasm_simd_extended_load::wasm_simd_memory::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub open spec fn bytes()->Seq<u8>{Seq::new(8,|i:int|i as u8)}
proof fn incorrect_signed_i8_extending_load_zero_extends()
    ensures extend_lane(1,true,0x80)==0x80u64,
{lemma_extended_lane_examples();}
proof fn incorrect_unsigned_i8_extending_load_sign_extends()
    ensures extend_lane(1,false,0x80)==0xff80u64,
{lemma_extended_lane_examples();}
proof fn incorrect_signed_i16_extending_load_zero_extends()
    ensures extend_lane(2,true,0x8000)==0x8000u64,
{lemma_extended_lane_examples();}
proof fn incorrect_signed_i32_extending_load_zero_extends()
    ensures extend_lane(4,true,0x8000_0000)==0x8000_0000u64,
{lemma_extended_lane_examples();}
proof fn incorrect_extending_load_requires_sixteen_bytes()
    ensures extended_load_vector(bytes(),0,1,false).is_none(),
{lemma_extended_load_lane(bytes(),0,1,false,0);}
proof fn incorrect_extending_load_accepts_eight_byte_lane_width()
    ensures extended_load_vector(bytes(),0,8,false).is_some(),
{}
proof fn incorrect_extending_load_loses_last_source_byte()
    ensures lane_extract(extended_load_vector(bytes(),0,1,false).unwrap(),2,7)==Some(0u64),
{
    lemma_extended_load_lane(bytes(),0,1,false,7);
    assert(bytes()[7]==7u8);assert(7u64<<0u64==7u64)by(bit_vector);
}
proof fn incorrect_extending_load_accepts_missing_eighth_source_byte()
    ensures extended_load_vector(bytes(),1,2,true).is_some(),
{}
pub open spec fn sample(base:u32)->SimdFrame{
    SimdFrame{pc:0,locals:Seq::empty(),stack:seq![SimdOperand::Int(Value::I32(base))],
        store:Store{memories:seq![bytes()],globals:Seq::empty()}}
}
pub open spec fn arg(offset:nat)->MemArg{MemArg{memory:0,offset,address_type:ValueType::I32}}
pub proof fn lemma_decoded(base:u32,offset:nat)
    requires offset<4294967296,
    ensures decode_simd_mem(sample(base),arg(offset),SimdMemMode::Load128)==Some(SimdMemInputs{base:base as nat,vector:None,prefix:Seq::empty()}),
{
    let s=sample(base);
    assert(s.stack.len()==1&&s.stack[0]==SimdOperand::Int(Value::I32(base)));
    assert(s.stack.subrange(0,0) =~= Seq::<SimdOperand>::empty());
    assert(s.store.memories.len()==1&&s.store.memories[0].len()==8);
    assert(valid_memory_arg(s.store.memories[0],arg(offset)));
}
proof fn incorrect_typed_extending_load_eight_byte_range_traps()
    ensures simd_extended_load_step(sample(0),arg(0),1,false)==SimdMemTransition::Trap(TrapKind::MemoryOutOfBounds,sample(0).store),
{
    lemma_decoded(0,0);
    lemma_extended_load_step(sample(0),arg(0),1,false,SimdMemInputs{base:0,vector:None,prefix:Seq::empty()});
}
proof fn incorrect_typed_extending_load_wraps_memory32_address()
    ensures simd_extended_load_step(sample(u32::MAX),arg(1),2,true)!=SimdMemTransition::Trap(TrapKind::MemoryOutOfBounds,sample(u32::MAX).store),
{
    lemma_decoded(u32::MAX,1);
    lemma_extended_load_step(sample(u32::MAX),arg(1),2,true,SimdMemInputs{base:4294967295,vector:None,prefix:Seq::empty()});
}

}
