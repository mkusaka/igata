//! Independent resolved mixed typed-ref projection of all six SIMD extending
//! loads. Map nominally distinct source models through exact selected bytes,
//! raw typed address, offset and PC; reattach the original Store/heap/locals.
//! No compiler, native Instance/GC allocation, validation or resource claim.
#[path="wasm_simd_mixed_typed_ref_steps.rs"]
pub mod wasm_simd_mixed_typed_ref_steps;
#[path="wasm_simd_extended_load.rs"]
pub mod wasm_simd_extended_load;
use vstd::prelude::*;
use wasm_simd_mixed_typed_ref_steps::*;
use wasm_simd_mixed_typed_ref_steps::wasm_gc_refs::*;
use wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::*;
use wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::wasm_simd_memory::*;
use wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::wasm_simd_memory::wasm_simd_bytes::*;
use wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::wasm_simd_memory::wasm_simd_bytes::wasm_semantics::*;
use wasm_simd_extended_load as ext;
use wasm_simd_extended_load::wasm_simd_memory as ext_mem;
use wasm_simd_extended_load::wasm_simd_memory::wasm_simd_bytes as ext_bytes;
use wasm_simd_extended_load::wasm_simd_memory::wasm_simd_bytes::wasm_semantics as ext_wasm;
verus! {
pub open spec fn ext_value(v:Value)->ext_wasm::Value{
    match v{Value::I32(n)=>ext_wasm::Value::I32(n),Value::I64(n)=>ext_wasm::Value::I64(n)}
}
pub open spec fn ext_address_type(t:ValueType)->ext_wasm::ValueType{
    match t{ValueType::I32=>ext_wasm::ValueType::I32,ValueType::I64=>ext_wasm::ValueType::I64}
}
pub open spec fn ext_arg(arg:MemArg)->ext_wasm::MemArg{
    ext_wasm::MemArg{memory:0,offset:arg.offset,address_type:ext_address_type(arg.address_type)}
}
pub open spec fn canonical_extended_frame(p:SimdFrame,arg:MemArg)->Option<ext_bytes::SimdFrame>{
    if arg.memory>=p.store.memories.len()||p.stack.len()!=1{None}else{match p.stack[0]{
        SimdOperand::Int(addr)=>Some(ext_bytes::SimdFrame{pc:p.pc,locals:Seq::empty(),stack:seq![ext_bytes::SimdOperand::Int(ext_value(addr))],store:ext_wasm::Store{memories:seq![p.store.memories[arg.memory as int]],globals:Seq::empty()}}),
        _=>None,
    }}
}
pub open spec fn canonical_ext_inputs(input:SimdMemInputs)->ext_mem::SimdMemInputs{
    ext_mem::SimdMemInputs{base:input.base,vector:None,prefix:Seq::empty()}
}
pub proof fn lemma_extended_canonical_decode(s:ResolvedMixedRefState,arg:MemArg,p:SimdFrame,input:SimdMemInputs)
    requires project_mixed_mem(s.frame,SimdMemMode::Load128)==Some(p),decode_simd_mem(p,arg,SimdMemMode::Load128)==Some(input),
    ensures canonical_extended_frame(p,arg).is_some(),({
        let q=canonical_extended_frame(p,arg).unwrap();let a=ext_arg(arg);
        q.pc==s.frame.pc&&q.store.memories.len()==1&&q.store.memories[0]==s.frame.store.memories[arg.memory as int]
        &&q.store.globals.len()==0&&q.locals.len()==0&&a.memory==0&&a.offset==arg.offset
        &&ext_mem::decode_simd_mem(q,a,ext_mem::SimdMemMode::Load128)==Some(canonical_ext_inputs(input))
    }),
{
    lemma_project_mixed_mem_shape(s.frame,SimdMemMode::Load128,p);
    lemma_project_mixed_mem_decode(s.frame,arg,SimdMemMode::Load128,p,input);
    assert(p.stack.len()==1&&input.vector.is_none());
    match p.stack[0]{SimdOperand::Int(v)=>{
        assert(address_value(v,arg.address_type)==Some(input.base));
        assert(valid_memory_arg(p.store.memories[arg.memory as int],arg));
        let q=canonical_extended_frame(p,arg).unwrap();let a=ext_arg(arg);
        assert(q.store.memories.len()==1&&q.store.memories[0]==p.store.memories[arg.memory as int]);
        match (v,arg.address_type){(Value::I32(_),ValueType::I32)=>{},(Value::I64(_),ValueType::I64)=>{},_=>{assert(false);}}
        assert(ext_wasm::address_value(ext_value(v),a.address_type)==Some(input.base));
        assert(ext_wasm::valid_memory_arg(q.store.memories[0],a));
        assert(q.stack.subrange(0,0) =~= Seq::<ext_bytes::SimdOperand>::empty());
    },_=>{assert(false);}}
}
pub open spec fn resolved_extended_load_step(s:ResolvedMixedRefState,arg:MemArg,w:nat,signed:bool)->ResolvedMixedMemStep{
    if !ext::extend_width_valid(w){ResolvedMixedMemStep::Invalid}
    else{match project_mixed_mem(s.frame,SimdMemMode::Load128){
        None=>ResolvedMixedMemStep::Invalid,
        Some(p)=>match decode_simd_mem(p,arg,SimdMemMode::Load128){
            None=>ResolvedMixedMemStep::Invalid,
            Some(input)=>match ext::extended_load_vector(p.store.memories[arg.memory as int],input.base+arg.offset,w,signed){
                None=>ResolvedMixedMemStep::Trap(TrapKind::MemoryOutOfBounds,s.frame.store,s.heap),
                Some(v)=>ResolvedMixedMemStep::Next(resolved_ref_next(s,MixedMemValue::Vector(v))),
            },
        },
    }}
}
pub proof fn lemma_resolved_extended_decoded(s:ResolvedMixedRefState,arg:MemArg,w:nat,signed:bool,p:SimdFrame,input:SimdMemInputs)
    requires resolved_mixed_ref_wf(s),ext::extend_width_valid(w),project_mixed_mem(s.frame,SimdMemMode::Load128)==Some(p),decode_simd_mem(p,arg,SimdMemMode::Load128)==Some(input),
    ensures ({
        let q=canonical_extended_frame(p,arg).unwrap();let a=ext_arg(arg);
        let bytes=s.frame.store.memories[arg.memory as int];let ea=input.base+arg.offset;
        if ea+8>bytes.len(){
            resolved_extended_load_step(s,arg,w,signed)==ResolvedMixedMemStep::Trap(TrapKind::MemoryOutOfBounds,s.frame.store,s.heap)
            &&ext::simd_extended_load_step(q,a,w,signed)==ext_mem::SimdMemTransition::Trap(ext_wasm::TrapKind::MemoryOutOfBounds,q.store)
        }else{
            let v=ext::extended_load_vector(bytes,ea,w,signed).unwrap();
            let t=resolved_ref_next(s,MixedMemValue::Vector(v));
            ext::extended_load_vector(bytes,ea,w,signed).is_some()&&vector_valid(v)
            &&ext::simd_extended_load_step(q,a,w,signed)==ext_mem::SimdMemTransition::Next(ext_bytes::simd_advance(q,seq![ext_bytes::SimdOperand::Vector(v)]))
            &&resolved_extended_load_step(s,arg,w,signed)==ResolvedMixedMemStep::Next(t)
            &&resolved_mixed_ref_wf(t)&&t.heap==s.heap&&t.frame.store==s.frame.store&&t.frame.locals==s.frame.locals
            &&t.frame.pc==s.frame.pc+1&&t.frame.stack.len()==s.frame.stack.len()&&t.frame.stack.last()==MixedMemValue::Vector(v)
            &&forall |k:int|0<=k<s.frame.stack.len()-1==>#[trigger] t.frame.stack[k]==s.frame.stack[k]
        }
    }),
{
    lemma_extended_canonical_decode(s,arg,p,input);
    lemma_project_mixed_mem_shape(s.frame,SimdMemMode::Load128,p);
    let q=canonical_extended_frame(p,arg).unwrap();let a=ext_arg(arg);
    let bytes=s.frame.store.memories[arg.memory as int];let ea=input.base+arg.offset;
    let ei=canonical_ext_inputs(input);
    assert(ei.prefix =~= Seq::<ext_bytes::SimdOperand>::empty());
    ext::lemma_extended_load_step(q,a,w,signed,ei);
    if ea+8<=bytes.len(){
        let v=ext::extended_load_vector(bytes,ea,w,signed).unwrap();
        assert(v.len()==16);assert(vector_valid(v));
        lemma_resolved_ref_next_wf(s,MixedMemValue::Vector(v));
    }
}
pub proof fn lemma_resolved_extended_lane(s:ResolvedMixedRefState,arg:MemArg,w:nat,signed:bool,p:SimdFrame,input:SimdMemInputs,i:nat)
    requires resolved_mixed_ref_wf(s),ext::extend_width_valid(w),project_mixed_mem(s.frame,SimdMemMode::Load128)==Some(p),decode_simd_mem(p,arg,SimdMemMode::Load128)==Some(input),input.base+arg.offset+8<=p.store.memories[arg.memory as int].len(),(i+1)*(2*w)<=16,
    ensures ({
        let bytes=s.frame.store.memories[arg.memory as int];let ea=input.base+arg.offset;
        match resolved_extended_load_step(s,arg,w,signed){
            ResolvedMixedMemStep::Next(t)=>match t.frame.stack.last(){
                MixedMemValue::Vector(v)=>ext_bytes::lane_extract(v,2*w,i)==Some(ext::extend_lane(w,signed,ext_wasm::load_le_width(bytes,ea+i*w,w).unwrap())),
                _=>false,
            },_=>false,
        }
    }),
{
    lemma_resolved_extended_decoded(s,arg,w,signed,p,input);
    ext::lemma_extended_load_lane(p.store.memories[arg.memory as int],input.base+arg.offset,w,signed,i);
}
pub proof fn lemma_resolved_extended_invalid(s:ResolvedMixedRefState,arg:MemArg,w:nat,signed:bool)
    requires !ext::extend_width_valid(w)||project_mixed_mem(s.frame,SimdMemMode::Load128).is_none()||decode_simd_mem(project_mixed_mem(s.frame,SimdMemMode::Load128).unwrap(),arg,SimdMemMode::Load128).is_none(),
    ensures resolved_extended_load_step(s,arg,w,signed)==ResolvedMixedMemStep::Invalid,
{}
pub open spec fn extended_witness_ref()->ResolvedRefSlot{ResolvedRefSlot{reference:GcRef::Null,ty:GcRefType{nullable:true,shared:false,kind:GcHeapKind::Any}}}
pub open spec fn extended_witness_arg()->MemArg{MemArg{memory:1,offset:0,address_type:ValueType::I32}}
pub open spec fn extended_witness(addr:u32)->ResolvedMixedRefState{
    let slot=extended_witness_ref();
    ResolvedMixedRefState{frame:MixedMemFrame{pc:19,locals:seq![MixedMemValue::Opaque(slot)],stack:seq![MixedMemValue::Opaque(slot),MixedMemValue::Float32(0x7f80_0001u32),MixedMemValue::Int(Value::I32(addr))],store:Store{memories:seq![Seq::new(65536,|j:int|0u8),Seq::new(65536,|j:int|if j==65528{128u8}else{0u8})],globals:seq![Global{value:Value::I64(7),mutable:true}]}},heap:GcHeap{types:Seq::empty(),objects:Seq::empty()}}
}
pub open spec fn extended_witness_projection(addr:u32)->SimdFrame{
    let s=extended_witness(addr);
    SimdFrame{pc:s.frame.pc,locals:Seq::empty(),stack:seq![SimdOperand::Int(Value::I32(addr))],store:s.frame.store}
}
pub open spec fn extended_witness_input(addr:u32)->SimdMemInputs{SimdMemInputs{base:addr as nat,vector:None,prefix:Seq::empty()}}
pub proof fn lemma_extended_witness_decode(addr:u32)
    ensures resolved_mixed_ref_wf(extended_witness(addr)),
        project_mixed_mem(extended_witness(addr).frame,SimdMemMode::Load128)==Some(extended_witness_projection(addr)),
        decode_simd_mem(extended_witness_projection(addr),extended_witness_arg(),SimdMemMode::Load128)==Some(extended_witness_input(addr)),
{
    let s=extended_witness(addr);let slot=extended_witness_ref();let p=extended_witness_projection(addr);let a=extended_witness_arg();
    assert(gc_matches(s.heap,slot.reference,slot.ty));
    assert(gc_ref_valid(s.heap,slot.reference)&&gc_ref_type_valid(s.heap,slot.ty));
    assert forall |k:int|0<=k<s.frame.stack.len() implies resolved_slot_matches(s.heap,#[trigger] s.frame.stack[k]) by{if k==0{}else if k==1{}else{assert(k==2);}}
    assert forall |k:int|0<=k<s.frame.locals.len() implies resolved_slot_matches(s.heap,#[trigger] s.frame.locals[k]) by{assert(k==0);}
    assert(p.stack.len()==1&&p.stack[0]==SimdOperand::Int(Value::I32(addr)));
    assert(a.memory==1&&p.store.memories.len()==2&&p.store.memories[1].len()==65536&&valid_memory_arg(p.store.memories[1],a));
    assert(p.stack.subrange(0,0) =~= Seq::<SimdOperand>::empty());
}
pub proof fn lemma_extended_end_page_witness()
    ensures ({
        let s=extended_witness(65528);let a=extended_witness_arg();
        let so=extended_witness(65529);
        resolved_mixed_memory_step(s,a,SimdMemMode::Load128)==ResolvedMixedMemStep::Trap(TrapKind::MemoryOutOfBounds,s.frame.store,s.heap)
        &&resolved_extended_load_step(so,a,1,true)==ResolvedMixedMemStep::Trap(TrapKind::MemoryOutOfBounds,so.frame.store,so.heap)
        &&resolved_extended_load_step(s,a,0,true)==ResolvedMixedMemStep::Invalid
        &&match resolved_extended_load_step(s,a,1,true){
            ResolvedMixedMemStep::Next(t)=>t.frame.pc==s.frame.pc+1&&t.heap==s.heap&&t.frame.store==s.frame.store&&t.frame.locals==s.frame.locals&&t.frame.stack[0]==MixedMemValue::Opaque(extended_witness_ref())&&t.frame.stack[1]==MixedMemValue::Float32(0x7f80_0001u32)
            &&match t.frame.stack.last(){MixedMemValue::Vector(v)=>ext_bytes::lane_extract(v,2,0)==Some(0xff80u64),_=>false},_=>false
        }&&match resolved_extended_load_step(s,a,1,false){
            ResolvedMixedMemStep::Next(t)=>match t.frame.stack.last(){MixedMemValue::Vector(v)=>ext_bytes::lane_extract(v,2,0)==Some(0x80u64),_=>false},_=>false
        }
    }),
{
    let s=extended_witness(65528);let a=extended_witness_arg();let p=extended_witness_projection(65528);let input=extended_witness_input(65528);
    lemma_extended_witness_decode(65528);lemma_extended_witness_decode(65529);
    lemma_resolved_refs_memory_oob(s,a,SimdMemMode::Load128,p,input);
    lemma_resolved_extended_decoded(extended_witness(65529),a,1,true,extended_witness_projection(65529),extended_witness_input(65529));
    lemma_resolved_extended_invalid(s,a,0,true);
    lemma_resolved_extended_decoded(s,a,1,true,p,input);
    lemma_resolved_extended_decoded(s,a,1,false,p,input);
    lemma_resolved_extended_lane(s,a,1,true,p,input,0);
    lemma_resolved_extended_lane(s,a,1,false,p,input,0);
    let bytes=s.frame.store.memories[1];
    assert(bytes[65528]==128u8);
    assert(bytes.len()==65536);
    assert(ext_wasm::valid_integer_memory_width(1));
    assert(65528nat+1<=bytes.len());
    assert((0x80u64<<0u64)==0x80u64) by(bit_vector);
    assert(ext_wasm::le_byte(bytes,65528,0)==((bytes[65528] as u64)<<0u64));
    assert(ext_wasm::le_byte(bytes,65528,0)==0x80u64);
    assert(ext_wasm::load_le_width(bytes,65528,1)==Some(ext_wasm::le_byte(bytes,65528,0)));
    assert(ext_wasm::load_le_width(bytes,65528,1)==Some(0x80u64));
    ext::lemma_extended_lane_examples();
}
}
