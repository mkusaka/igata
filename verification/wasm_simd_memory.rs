//! Independent v128 memory semantics for full/lane/splat/zero accesses,
//! with mathematical memory32/64 effective addresses and whole-store traps.
#[path="wasm_simd_bytes.rs"]
pub mod wasm_simd_bytes;
use vstd::prelude::*;
use wasm_simd_bytes::*;
use wasm_simd_bytes::wasm_semantics::*;

verus! {
pub ghost enum SimdMemMode {
    Load128,Store128,LoadLane{width:nat,index:nat},StoreLane{width:nat,index:nat},LoadSplat(nat),LoadZero(nat),
}
pub ghost struct SimdMemInputs{pub base:nat,pub vector:Option<Seq<u8>>,pub prefix:Seq<SimdOperand>}
pub ghost enum SimdMemTransition{Next(SimdFrame),Trap(TrapKind,Store),Invalid}
pub open spec fn simd_mem_width(mode:SimdMemMode)->nat{
    match mode{SimdMemMode::Load128|SimdMemMode::Store128=>16,SimdMemMode::LoadLane{width,..}|SimdMemMode::StoreLane{width,..}
        |SimdMemMode::LoadSplat(width)|SimdMemMode::LoadZero(width)=>width}
}
pub open spec fn simd_mem_stores(mode:SimdMemMode)->bool{
    match mode{SimdMemMode::Store128|SimdMemMode::StoreLane{..}=>true,_=>false}
}
pub open spec fn simd_mem_dual(mode:SimdMemMode)->bool{
    match mode{SimdMemMode::Store128|SimdMemMode::StoreLane{..}|SimdMemMode::LoadLane{..}=>true,_=>false}
}
pub open spec fn simd_mem_mode_valid(mode:SimdMemMode)->bool{
    match mode{
        SimdMemMode::Load128|SimdMemMode::Store128=>true,
        SimdMemMode::LoadLane{width,index}|SimdMemMode::StoreLane{width,index}=>valid_integer_memory_width(width)&&(index+1)*width<=16,
        SimdMemMode::LoadSplat(w)=>valid_integer_memory_width(w),
        SimdMemMode::LoadZero(w)=>w==4||w==8,
    }
}
pub open spec fn decode_simd_mem(s:SimdFrame,arg:MemArg,mode:SimdMemMode)->Option<SimdMemInputs>{
    let len=s.stack.len();let count:nat=if simd_mem_dual(mode){2}else{1};
    if !simd_mem_mode_valid(mode)||arg.memory>=s.store.memories.len()||len<count{None}
    else if !valid_memory_arg(s.store.memories[arg.memory as int],arg){None}
    else{
        let prefix=s.stack.subrange(0,(len-count) as int);
        match s.stack[(len-count) as int]{
            SimdOperand::Int(addr)=>match address_value(addr,arg.address_type){
                Some(base)=>if count==1{Some(SimdMemInputs{base,vector:None,prefix})}
                else{match s.stack.last(){SimdOperand::Vector(v)=>if vector_valid(v){Some(SimdMemInputs{base,vector:Some(v),prefix})}else{None},_=>None}},
                None=>None,
            },_=>None,
        }
    }
}
pub open spec fn load_vector128(bytes:Seq<u8>,ea:nat)->Option<Seq<u8>>{
    if ea+16>bytes.len(){None}else{Some(bytes.subrange(ea as int,(ea+16) as int))}
}
pub open spec fn store_vector128(bytes:Seq<u8>,ea:nat,v:Seq<u8>)->Option<Seq<u8>>{
    if ea+16>bytes.len()||!vector_valid(v){None}else{
        Some(Seq::new(bytes.len(),|i:int|if ea<=i<ea+16{v[i-ea as int]}else{bytes[i]}))
    }
}
pub open spec fn simd_mem_load_result(bytes:Seq<u8>,ea:nat,mode:SimdMemMode,input:Option<Seq<u8>>)->Option<Seq<u8>>{
    match mode{
        SimdMemMode::Load128=>load_vector128(bytes,ea),
        SimdMemMode::LoadLane{width,index}=>match (load_le_width(bytes,ea,width),input){
            (Some(raw),Some(v))=>lane_replace(v,width,index,raw),_=>None,
        },
        SimdMemMode::LoadSplat(width)=>match load_le_width(bytes,ea,width){Some(raw)=>Some(lane_splat(width,raw)),None=>None},
        SimdMemMode::LoadZero(width)=>match load_le_width(bytes,ea,width){
            Some(raw)=>lane_replace(Seq::new(16,|i:int|0u8),width,0,raw),None=>None,
        },
        _=>None,
    }
}
pub open spec fn simd_mem_store_result(bytes:Seq<u8>,ea:nat,mode:SimdMemMode,v:Seq<u8>)->Option<Seq<u8>>{
    match mode{
        SimdMemMode::Store128=>store_vector128(bytes,ea,v),
        SimdMemMode::StoreLane{width,index}=>match lane_extract(v,width,index){
            Some(raw)=>store_le_width(bytes,ea,width,raw),None=>None,
        },
        _=>None,
    }
}
#[verifier::opaque]
pub open spec fn simd_memory_step(s:SimdFrame,arg:MemArg,mode:SimdMemMode)->SimdMemTransition{
    match decode_simd_mem(s,arg,mode){
        None=>SimdMemTransition::Invalid,
        Some(input)=>{
            let bytes=s.store.memories[arg.memory as int];let ea=input.base+arg.offset;
            if ea+simd_mem_width(mode)>bytes.len(){SimdMemTransition::Trap(TrapKind::MemoryOutOfBounds,s.store)}
            else if simd_mem_stores(mode){
                match simd_mem_store_result(bytes,ea,mode,input.vector.unwrap()){
                    Some(written)=>SimdMemTransition::Next(SimdFrame{pc:s.pc+1,stack:input.prefix,
                        store:Store{memories:s.store.memories.update(arg.memory as int,written),..s.store},..s}),
                    None=>SimdMemTransition::Invalid,
                }
            }else{
                match simd_mem_load_result(bytes,ea,mode,input.vector){
                    Some(v)=>SimdMemTransition::Next(simd_advance(s,input.prefix.push(SimdOperand::Vector(v)))),
                    None=>SimdMemTransition::Invalid,
                }
            }
        },
    }
}

pub proof fn lemma_full_vector_roundtrip(bytes:Seq<u8>,ea:nat,v:Seq<u8>)
    requires vector_valid(v),ea+16<=bytes.len(),
    ensures store_vector128(bytes,ea,v).is_some(),store_vector128(bytes,ea,v).unwrap().len()==bytes.len(),
        load_vector128(store_vector128(bytes,ea,v).unwrap(),ea)==Some(v),
        forall |j:int|0<=j<bytes.len()&&(j<ea||j>=ea+16)
            ==>#[trigger] store_vector128(bytes,ea,v).unwrap()[j]==bytes[j],
{
    let written=store_vector128(bytes,ea,v).unwrap();
    assert(written.subrange(ea as int,(ea+16) as int) =~= v);
}
pub proof fn lemma_simd_mem_oob(s:SimdFrame,arg:MemArg,mode:SimdMemMode,input:SimdMemInputs)
    requires decode_simd_mem(s,arg,mode)==Some(input),
        input.base+arg.offset+simd_mem_width(mode)>s.store.memories[arg.memory as int].len(),
    ensures simd_memory_step(s,arg,mode)==SimdMemTransition::Trap(TrapKind::MemoryOutOfBounds,s.store),
{
    reveal(simd_memory_step);
}
pub proof fn lemma_simd_mem_write_scope(s:SimdFrame,arg:MemArg,mode:SimdMemMode,input:SimdMemInputs)
    requires decode_simd_mem(s,arg,mode)==Some(input),simd_mem_stores(mode),
        input.base+arg.offset+simd_mem_width(mode)<=s.store.memories[arg.memory as int].len(),
    ensures ({
        let bytes=s.store.memories[arg.memory as int];let ea=input.base+arg.offset;
        let written=simd_mem_store_result(bytes,ea,mode,input.vector.unwrap()).unwrap();
        simd_mem_store_result(bytes,ea,mode,input.vector.unwrap()).is_some()
            &&written.len()==bytes.len()
            &&(forall |j:int|0<=j<bytes.len()&&(j<ea||j>=ea+simd_mem_width(mode))==>#[trigger] written[j]==bytes[j])
            &&simd_memory_step(s,arg,mode)==SimdMemTransition::Next(SimdFrame{pc:s.pc+1,stack:input.prefix,
                store:Store{memories:s.store.memories.update(arg.memory as int,written),..s.store},..s})
    }),
{
    let bytes=s.store.memories[arg.memory as int];let ea=input.base+arg.offset;let v=input.vector.unwrap();
    assert(vector_valid(v));
    let w=simd_mem_width(mode);
    let result=simd_mem_store_result(bytes,ea,mode,v);
    match mode{
        SimdMemMode::Store128=>{
            lemma_full_vector_roundtrip(bytes,ea,v);
            assert(result==store_vector128(bytes,ea,v));
            assert(w==16);
        },
        SimdMemMode::StoreLane{width,index}=>{
            assert(lane_valid(v,width,index));
            assert(index*width+width==(index+1)*width)by(nonlinear_arith);
            assert(lane_extract(v,width,index).is_some());
            let raw=lane_extract(v,width,index).unwrap();
            lemma_le_width_roundtrip(bytes,ea,width,raw);
            assert(result==store_le_width(bytes,ea,width,raw));
            assert(w==width);
        },_=>{assert(!simd_mem_stores(mode));},
    }
    assert(result.is_some());let written=result.unwrap();assert(written.len()==bytes.len());
    assert forall |j:int|0<=j<bytes.len()&&(j<ea||j>=ea+w) implies #[trigger] written[j]==bytes[j] by{
        match mode{
            SimdMemMode::Store128=>{assert(written==store_vector128(bytes,ea,v).unwrap());},
            SimdMemMode::StoreLane{width,index}=>{assert(written==store_le_width(bytes,ea,width,lane_extract(v,width,index).unwrap()).unwrap());},
            _=>{assert(!simd_mem_stores(mode));},
        }
    }
    reveal(simd_memory_step);
    assert(simd_memory_step(s,arg,mode)==SimdMemTransition::Next(SimdFrame{pc:s.pc+1,stack:input.prefix,
                store:Store{memories:s.store.memories.update(arg.memory as int,written),..s.store},..s}));
}
pub proof fn lemma_simd_load_lane(s:SimdFrame,arg:MemArg,w:nat,i:nat,input:SimdMemInputs)
    requires decode_simd_mem(s,arg,SimdMemMode::LoadLane{width:w,index:i})==Some(input),
        input.base+arg.offset+w<=s.store.memories[arg.memory as int].len(),
    ensures ({
        let bytes=s.store.memories[arg.memory as int];let ea=input.base+arg.offset;
        let raw=load_le_width(bytes,ea,w).unwrap();let old=input.vector.unwrap();let new=lane_replace(old,w,i,raw).unwrap();
        simd_memory_step(s,arg,SimdMemMode::LoadLane{width:w,index:i})==SimdMemTransition::Next(simd_advance(s,input.prefix.push(SimdOperand::Vector(new))))
        && lane_extract(new,w,i)==Some(low_memory_word(raw,w))
        && (forall |j:nat|j!=i&&lane_valid(old,w,j)==>#[trigger] lane_extract(new,w,j)==lane_extract(old,w,j))
    }),
{
    let b=s.store.memories[arg.memory as int];let ea=input.base+arg.offset;let v=input.vector.unwrap();let raw=load_le_width(b,ea,w).unwrap();
    assert(lane_valid(v,w,i));
    lemma_lane_replace_extract(v,w,i,raw);
    let new=lane_replace(v,w,i,raw).unwrap();
    assert forall |j:nat|j!=i&&lane_valid(v,w,j) implies #[trigger] lane_extract(new,w,j)==lane_extract(v,w,j) by{
        lemma_other_lane_unchanged(v,w,i,j,raw);
    }
    reveal(simd_memory_step);
}
pub proof fn lemma_simd_load_splat(s:SimdFrame,arg:MemArg,w:nat,input:SimdMemInputs)
    requires decode_simd_mem(s,arg,SimdMemMode::LoadSplat(w))==Some(input),
        input.base+arg.offset+w<=s.store.memories[arg.memory as int].len(),
    ensures ({
        let raw=load_le_width(s.store.memories[arg.memory as int],input.base+arg.offset,w).unwrap();let v=lane_splat(w,raw);
        simd_memory_step(s,arg,SimdMemMode::LoadSplat(w))==SimdMemTransition::Next(simd_advance(s,input.prefix.push(SimdOperand::Vector(v))))
        &&(forall |i:nat|(i+1)*w<=16 ==> #[trigger] lane_extract(v,w,i)==Some(low_memory_word(raw,w)))
    }),
{
    let raw=load_le_width(s.store.memories[arg.memory as int],input.base+arg.offset,w).unwrap();let v=lane_splat(w,raw);
    assert forall |i:nat|(i+1)*w<=16 implies #[trigger] lane_extract(v,w,i)==Some(low_memory_word(raw,w)) by{
        lemma_splat_lane(w,raw,i);
    }
    reveal(simd_memory_step);
}
pub proof fn lemma_simd_load_zero(s:SimdFrame,arg:MemArg,w:nat,input:SimdMemInputs)
    requires decode_simd_mem(s,arg,SimdMemMode::LoadZero(w))==Some(input),
        input.base+arg.offset+w<=s.store.memories[arg.memory as int].len(),
    ensures ({
        let raw=load_le_width(s.store.memories[arg.memory as int],input.base+arg.offset,w).unwrap();
        let v=lane_replace(Seq::new(16,|i:int|0u8),w,0,raw).unwrap();
        simd_memory_step(s,arg,SimdMemMode::LoadZero(w))==SimdMemTransition::Next(simd_advance(s,input.prefix.push(SimdOperand::Vector(v))))
        &&lane_extract(v,w,0)==Some(low_memory_word(raw,w))
        &&(forall |j:nat|w<=j<16 ==> #[trigger] v[j as int]==0u8)
    }),
{
    let raw=load_le_width(s.store.memories[arg.memory as int],input.base+arg.offset,w).unwrap();
    let z=Seq::new(16,|i:int|0u8);
    assert(lane_valid(z,w,0));lemma_lane_replace_extract(z,w,0,raw);
    reveal(simd_memory_step);
}
pub proof fn lemma_simd_full_load(s:SimdFrame,arg:MemArg,input:SimdMemInputs)
    requires decode_simd_mem(s,arg,SimdMemMode::Load128)==Some(input),
        input.base+arg.offset+16<=s.store.memories[arg.memory as int].len(),
    ensures ({
        let ea=input.base+arg.offset;let bytes=s.store.memories[arg.memory as int];
        let v=bytes.subrange(ea as int,(ea+16) as int);
        vector_valid(v)&&simd_memory_step(s,arg,SimdMemMode::Load128)==SimdMemTransition::Next(simd_advance(s,input.prefix.push(SimdOperand::Vector(v))))
    }),
{reveal(simd_memory_step);}
pub proof fn lemma_simd_store_lane_exact(s:SimdFrame,arg:MemArg,w:nat,i:nat,input:SimdMemInputs)
    requires decode_simd_mem(s,arg,SimdMemMode::StoreLane{width:w,index:i})==Some(input),
        input.base+arg.offset+w<=s.store.memories[arg.memory as int].len(),
    ensures ({
        let ea=input.base+arg.offset;let bytes=s.store.memories[arg.memory as int];let v=input.vector.unwrap();
        let mode=SimdMemMode::StoreLane{width:w,index:i};
        let written=simd_mem_store_result(bytes,ea,mode,v).unwrap();
        load_le_width(written,ea,w)==Some(low_memory_word(lane_extract(v,w,i).unwrap(),w))
    }),
{
    let ea=input.base+arg.offset;let bytes=s.store.memories[arg.memory as int];let v=input.vector.unwrap();
    assert(lane_valid(v,w,i));
    lemma_le_width_roundtrip(bytes,ea,w,lane_extract(v,w,i).unwrap());
}

}
