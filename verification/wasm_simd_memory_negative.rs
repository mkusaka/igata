//! Incorrect SIMD full/lane/splat/zero memory and mathematical address contracts.
mod wasm_simd_memory;
use vstd::prelude::*;
use wasm_simd_memory::*;
use wasm_simd_memory::wasm_simd_bytes::*;
use wasm_simd_memory::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub open spec fn vect()->Seq<u8>{Seq::new(16,|i:int|255u8)}
pub open spec fn frame(stack:Seq<SimdOperand>)->SimdFrame{
    SimdFrame{pc:3,locals:Seq::empty(),stack,
        store:Store{memories:seq![Seq::new(32,|i:int|i as u8),Seq::new(16,|i:int|7u8)],globals:seq![Global{value:Value::I32(9),mutable:true}]}}
}
pub open spec fn arg()->MemArg{MemArg{memory:0,offset:0,address_type:ValueType::I32}}
// Derive the concrete validated operand decoding; a failed fixture
// precondition must not be counted as an intended negative control.
pub proof fn lemma_decode_one(base:u32,offset:nat,mode:SimdMemMode)
    requires simd_mem_mode_valid(mode),!simd_mem_dual(mode),offset<4294967296,
    ensures decode_simd_mem(frame(seq![SimdOperand::Int(Value::I32(base))]),MemArg{offset,..arg()},mode)
        ==Some(SimdMemInputs{base:base as nat,vector:None,prefix:Seq::empty()}),
{
    let s=frame(seq![SimdOperand::Int(Value::I32(base))]);let a=MemArg{offset,..arg()};
    assert(s.stack.len()==1&&s.stack[0]==SimdOperand::Int(Value::I32(base)));
    assert(s.store.memories.len()==2&&s.store.memories[0].len()==32);
    assert(valid_memory_arg(s.store.memories[0],a));
    assert(s.stack.subrange(0,0) =~= Seq::<SimdOperand>::empty());
}
pub proof fn lemma_decode_two(base:u32,offset:nat,mode:SimdMemMode)
    requires simd_mem_mode_valid(mode),simd_mem_dual(mode),offset<4294967296,
    ensures decode_simd_mem(frame(seq![SimdOperand::Int(Value::I32(base)),SimdOperand::Vector(vect())]),MemArg{offset,..arg()},mode)
        ==Some(SimdMemInputs{base:base as nat,vector:Some(vect()),prefix:Seq::empty()}),
{
    let s=frame(seq![SimdOperand::Int(Value::I32(base)),SimdOperand::Vector(vect())]);let a=MemArg{offset,..arg()};
    assert(s.stack.len()==2&&s.stack[0]==SimdOperand::Int(Value::I32(base))&&s.stack.last()==SimdOperand::Vector(vect()));
    assert(s.store.memories.len()==2&&s.store.memories[0].len()==32);
    assert(valid_memory_arg(s.store.memories[0],a)&&vector_valid(vect()));
    assert(s.stack.subrange(0,0) =~= Seq::<SimdOperand>::empty());
}
proof fn incorrect_full_vector_load_allows_missing_final_byte()
    ensures load_vector128(Seq::new(16,|i:int|0u8),1).is_some(),
{}
proof fn incorrect_full_vector_store_overwrites_neighbor()
    ensures store_vector128(Seq::new(32,|i:int|i as u8),8,vect()).unwrap()[7]==255u8,
{lemma_full_vector_roundtrip(Seq::new(32,|i:int|i as u8),8,vect());}
proof fn incorrect_full_vector_roundtrip_loses_byte()
    ensures load_vector128(store_vector128(Seq::new(32,|i:int|0u8),8,vect()).unwrap(),8)!=Some(vect()),
{lemma_full_vector_roundtrip(Seq::new(32,|i:int|0u8),8,vect());}
proof fn incorrect_load_lane_changes_neighbor()
    ensures ({
        let s=frame(seq![SimdOperand::Int(Value::I32(1)),SimdOperand::Vector(vect())]);
        match simd_memory_step(s,arg(),SimdMemMode::LoadLane{width:1,index:3}){
            SimdMemTransition::Next(next)=>match next.stack.last(){SimdOperand::Vector(v)=>lane_extract(v,1,4)!=lane_extract(vect(),1,4),_=>false},_=>false
        }
    }),
{
    let s=frame(seq![SimdOperand::Int(Value::I32(1)),SimdOperand::Vector(vect())]);
    let input=SimdMemInputs{base:1,vector:Some(vect()),prefix:Seq::empty()};
    lemma_decode_two(1,0,SimdMemMode::LoadLane{width:1,index:3});
    lemma_simd_load_lane(s,arg(),1,3,input);
}
proof fn incorrect_store_lane_changes_following_byte()
    ensures ({
        let s=frame(seq![SimdOperand::Int(Value::I32(4)),SimdOperand::Vector(vect())]);
        match simd_memory_step(s,arg(),SimdMemMode::StoreLane{width:1,index:3}){
            SimdMemTransition::Next(next)=>next.store.memories[0][5]==255u8,_=>false
        }
    }),
{
    let s=frame(seq![SimdOperand::Int(Value::I32(4)),SimdOperand::Vector(vect())]);
    let mode=SimdMemMode::StoreLane{width:1,index:3};let input=SimdMemInputs{base:4,vector:Some(vect()),prefix:Seq::empty()};
    lemma_decode_two(4,0,mode);
    lemma_simd_mem_write_scope(s,arg(),mode,input);
}
proof fn incorrect_load_splat_omits_last_lane()
    ensures ({
        let s=frame(seq![SimdOperand::Int(Value::I32(1))]);
        match simd_memory_step(s,arg(),SimdMemMode::LoadSplat(1)){
            SimdMemTransition::Next(next)=>match next.stack.last(){SimdOperand::Vector(v)=>lane_extract(v,1,15)!=Some(1u64),_=>false},_=>false
        }
    }),
{
    let s=frame(seq![SimdOperand::Int(Value::I32(1))]);
    let input=SimdMemInputs{base:1,vector:None,prefix:Seq::empty()};
    lemma_decode_one(1,0,SimdMemMode::LoadSplat(1));
    lemma_simd_load_splat(s,arg(),1,input);
    assert(s.store.memories[0][1]==1u8);
    assert(1u64<<0u64==1u64)by(bit_vector);
    assert(le_byte(s.store.memories[0],1,0)==1u64);
}
proof fn incorrect_load_zero_leaves_upper_byte_nonzero()
    ensures ({
        let s=frame(seq![SimdOperand::Int(Value::I32(1))]);
        match simd_memory_step(s,arg(),SimdMemMode::LoadZero(4)){
            SimdMemTransition::Next(next)=>match next.stack.last(){SimdOperand::Vector(v)=>v[15]!=0u8,_=>false},_=>false
        }
    }),
{let s=frame(seq![SimdOperand::Int(Value::I32(1))]);lemma_decode_one(1,0,SimdMemMode::LoadZero(4));lemma_simd_load_zero(s,arg(),4,SimdMemInputs{base:1,vector:None,prefix:Seq::empty()});}
proof fn incorrect_128bit_store_tail_does_not_trap()
    ensures ({
        let s=frame(seq![SimdOperand::Int(Value::I32(17)),SimdOperand::Vector(vect())]);
        simd_memory_step(s,arg(),SimdMemMode::Store128)!=SimdMemTransition::Trap(TrapKind::MemoryOutOfBounds,s.store)
    }),
{
    let s=frame(seq![SimdOperand::Int(Value::I32(17)),SimdOperand::Vector(vect())]);
    lemma_decode_two(17,0,SimdMemMode::Store128);
    lemma_simd_mem_oob(s,arg(),SimdMemMode::Store128,SimdMemInputs{base:17,vector:Some(vect()),prefix:Seq::empty()});
}
proof fn incorrect_memory32_simd_effective_address_wraps()
    ensures ({
        let s=frame(seq![SimdOperand::Int(Value::I32(u32::MAX))]);
        simd_memory_step(s,MemArg{offset:1,..arg()},SimdMemMode::Load128)!=SimdMemTransition::Trap(TrapKind::MemoryOutOfBounds,s.store)
    }),
{
    let s=frame(seq![SimdOperand::Int(Value::I32(u32::MAX))]);
    lemma_decode_one(u32::MAX,1,SimdMemMode::Load128);
    lemma_simd_mem_oob(s,MemArg{offset:1,..arg()},SimdMemMode::Load128,SimdMemInputs{base:4294967295,vector:None,prefix:Seq::empty()});
}
proof fn incorrect_simd_store_changes_other_memory()
    ensures ({
        let s=frame(seq![SimdOperand::Int(Value::I32(0)),SimdOperand::Vector(vect())]);
        match simd_memory_step(s,arg(),SimdMemMode::Store128){
            SimdMemTransition::Next(next)=>next.store.memories[1]!=s.store.memories[1],_=>false
        }
    }),
{
    let s=frame(seq![SimdOperand::Int(Value::I32(0)),SimdOperand::Vector(vect())]);
    lemma_decode_two(0,0,SimdMemMode::Store128);
    lemma_simd_mem_write_scope(s,arg(),SimdMemMode::Store128,SimdMemInputs{base:0,vector:Some(vect()),prefix:Seq::empty()});
}
}
