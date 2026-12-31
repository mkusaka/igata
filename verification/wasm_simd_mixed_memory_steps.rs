//! Independent mixed-prefix SIMD memory source projection. Only top Int/Vec
//! operands are decoded by existing SimdFrame memory semantics; opaque prefix
//! values (which may stand for refs) are preserved, not validated or created.
//! No actual native Instance/dispatcher/lock/resource proof.
#[path="wasm_simd_memory.rs"]
pub mod wasm_simd_memory;
use vstd::prelude::*;
use wasm_simd_memory::*;
use wasm_simd_memory::wasm_simd_bytes::*;
use wasm_simd_memory::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub ghost enum MixedMemValue<O>{Int(Value),Float32(u32),Float64(u64),Vector(Seq<u8>),Opaque(O)}
pub ghost struct MixedMemFrame<O>{pub pc:nat,pub locals:Seq<MixedMemValue<O>>,pub stack:Seq<MixedMemValue<O>>,pub store:Store}
pub ghost enum MixedMemStep<O>{Next(MixedMemFrame<O>),Trap(TrapKind,Store),Invalid}
pub open spec fn mixed_mem_count(mode:SimdMemMode)->nat{if simd_mem_dual(mode){2}else{1}}
pub open spec fn mixed_mem_prefix<O>(s:MixedMemFrame<O>,mode:SimdMemMode)->Seq<MixedMemValue<O>>{
    s.stack.subrange(0,(s.stack.len()-mixed_mem_count(mode)) as int)
}
pub open spec fn project_mixed_mem<O>(s:MixedMemFrame<O>,mode:SimdMemMode)->Option<SimdFrame>{
    let n=mixed_mem_count(mode);let l=s.stack.len();
    if l<n{None}else{match s.stack[(l-n) as int]{
        MixedMemValue::Int(a)=>if n==1{Some(SimdFrame{pc:s.pc,locals:Seq::empty(),stack:seq![SimdOperand::Int(a)],store:s.store})}
            else{match s.stack.last(){MixedMemValue::Vector(v)=>Some(SimdFrame{pc:s.pc,locals:Seq::empty(),stack:seq![SimdOperand::Int(a),SimdOperand::Vector(v)],store:s.store}),_=>None}},
        _=>None,
    }}
}
pub open spec fn lift_mixed_mem_next<O>(s:MixedMemFrame<O>,mode:SimdMemMode,next:SimdFrame)->Option<MixedMemFrame<O>>{
    let prefix=mixed_mem_prefix(s,mode);
    if simd_mem_stores(mode){if next.stack.len()==0{Some(MixedMemFrame{pc:next.pc,locals:s.locals,stack:prefix,store:next.store})}else{None}}
    else if next.stack.len()==1{match next.stack[0]{SimdOperand::Vector(v)=>Some(MixedMemFrame{pc:next.pc,locals:s.locals,stack:prefix.push(MixedMemValue::Vector(v)),store:next.store}),_=>None}}
    else{None}
}
pub open spec fn mixed_mem_step<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode)->MixedMemStep<O>{
    match project_mixed_mem(s,mode){None=>MixedMemStep::Invalid,Some(p)=>match simd_memory_step(p,arg,mode){
        SimdMemTransition::Invalid=>MixedMemStep::Invalid,SimdMemTransition::Trap(kind,store)=>MixedMemStep::Trap(kind,store),
        SimdMemTransition::Next(next)=>match lift_mixed_mem_next(s,mode,next){Some(m)=>MixedMemStep::Next(m),None=>MixedMemStep::Invalid},
    }}
}
pub proof fn lemma_project_mixed_mem_shape<O>(s:MixedMemFrame<O>,mode:SimdMemMode,p:SimdFrame)
    requires project_mixed_mem(s,mode)==Some(p),
    ensures s.stack.len()>=mixed_mem_count(mode),p.stack.len()==mixed_mem_count(mode),p.pc==s.pc,p.store==s.store,p.locals.len()==0,
        match s.stack[(s.stack.len()-mixed_mem_count(mode)) as int]{MixedMemValue::Int(a)=>p.stack[0]==SimdOperand::Int(a),_=>false},
        simd_mem_dual(mode)==>match s.stack.last(){MixedMemValue::Vector(v)=>p.stack.last()==SimdOperand::Vector(v),_=>false},
{}
pub proof fn lemma_project_mixed_mem_decode<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode,p:SimdFrame,input:SimdMemInputs)
    requires project_mixed_mem(s,mode)==Some(p),decode_simd_mem(p,arg,mode)==Some(input),
    ensures input.prefix==Seq::<SimdOperand>::empty(),p.store==s.store,p.pc==s.pc,
        arg.memory<s.store.memories.len(),s.stack.len()>=mixed_mem_count(mode),
{
    lemma_project_mixed_mem_shape(s,mode,p);assert(input.prefix =~= Seq::<SimdOperand>::empty());
}
pub proof fn lemma_projected_simd_mem_next_shape(p:SimdFrame,arg:MemArg,mode:SimdMemMode,next:SimdFrame)
    requires p.stack.len()==mixed_mem_count(mode),simd_memory_step(p,arg,mode)==SimdMemTransition::Next(next),
    ensures next.pc==p.pc+1,next.locals==p.locals,
        if simd_mem_stores(mode){next.stack.len()==0}else{next.stack.len()==1&&(match next.stack.last(){SimdOperand::Vector(_)=>true,_=>false})&&next.store==p.store},
{
    reveal(simd_memory_step);let input=decode_simd_mem(p,arg,mode).unwrap();assert(input.prefix =~= Seq::<SimdOperand>::empty());
}
pub proof fn lemma_mixed_mem_next<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode,p:SimdFrame,next:SimdFrame)
    requires project_mixed_mem(s,mode)==Some(p),simd_memory_step(p,arg,mode)==SimdMemTransition::Next(next),
    ensures lift_mixed_mem_next(s,mode,next).is_some(),mixed_mem_step(s,arg,mode)==MixedMemStep::Next(lift_mixed_mem_next(s,mode,next).unwrap()),
        ({let m=lift_mixed_mem_next(s,mode,next).unwrap();let n=mixed_mem_count(mode);m.pc==s.pc+1&&m.locals==s.locals&&m.store==next.store&&
            m.stack.len()==s.stack.len()-n+(if simd_mem_stores(mode){0int}else{1int})&&forall |k:int|0<=k<s.stack.len()-n==>#[trigger] m.stack[k]==s.stack[k]}),
        !simd_mem_stores(mode)==>lift_mixed_mem_next(s,mode,next).unwrap().store==s.store,
{
    lemma_project_mixed_mem_shape(s,mode,p);lemma_projected_simd_mem_next_shape(p,arg,mode,next);
    let m=lift_mixed_mem_next(s,mode,next).unwrap();let n=mixed_mem_count(mode);let prefix=mixed_mem_prefix(s,mode);
    assert forall |k:int|0<=k<s.stack.len()-n implies #[trigger] m.stack[k]==s.stack[k] by{assert(m.stack[k]==prefix[k]);}
}
pub proof fn lemma_mixed_mem_invalid<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode)
    requires project_mixed_mem(s,mode).is_none()||simd_memory_step(project_mixed_mem(s,mode).unwrap(),arg,mode)==SimdMemTransition::Invalid,
    ensures mixed_mem_step(s,arg,mode)==MixedMemStep::Invalid,
{}
pub proof fn lemma_mixed_mem_oob<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode,p:SimdFrame,input:SimdMemInputs)
    requires project_mixed_mem(s,mode)==Some(p),decode_simd_mem(p,arg,mode)==Some(input),
        input.base+arg.offset+simd_mem_width(mode)>p.store.memories[arg.memory as int].len(),
    ensures mixed_mem_step(s,arg,mode)==MixedMemStep::Trap(TrapKind::MemoryOutOfBounds,s.store),
{lemma_project_mixed_mem_shape(s,mode,p);lemma_simd_mem_oob(p,arg,mode,input);}
pub proof fn lemma_mixed_mem_store_exact<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode,p:SimdFrame,input:SimdMemInputs)
    requires project_mixed_mem(s,mode)==Some(p),decode_simd_mem(p,arg,mode)==Some(input),simd_mem_stores(mode),input.base+arg.offset+simd_mem_width(mode)<=p.store.memories[arg.memory as int].len(),
    ensures ({let ea=input.base+arg.offset;let bytes=s.store.memories[arg.memory as int];let result=simd_mem_store_result(bytes,ea,mode,input.vector.unwrap());
        let m=MixedMemFrame{pc:s.pc+1,locals:s.locals,stack:mixed_mem_prefix(s,mode),store:Store{memories:s.store.memories.update(arg.memory as int,result.unwrap()),..s.store}};
        result.is_some()&&mixed_mem_step(s,arg,mode)==MixedMemStep::Next(m)&&m.store.globals==s.store.globals&&
        (forall |j:int|0<=j<bytes.len()&&(j<ea||j>=ea+simd_mem_width(mode))==>#[trigger] m.store.memories[arg.memory as int][j]==bytes[j])&&
        (forall |k:int|0<=k<s.store.memories.len()&&k!=arg.memory==>#[trigger] m.store.memories[k]==s.store.memories[k])}),
{
    lemma_project_mixed_mem_decode(s,arg,mode,p,input);lemma_simd_mem_write_scope(p,arg,mode,input);
    let bytes=s.store.memories[arg.memory as int];let ea=input.base+arg.offset;let result=simd_mem_store_result(bytes,ea,mode,input.vector.unwrap());
    let next=SimdFrame{pc:p.pc+1,stack:input.prefix,store:Store{memories:p.store.memories.update(arg.memory as int,result.unwrap()),..p.store},..p};
    lemma_mixed_mem_next(s,arg,mode,p,next);
}
pub proof fn lemma_mixed_mem_load_exact<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode,p:SimdFrame,input:SimdMemInputs,v:Seq<u8>)
    requires project_mixed_mem(s,mode)==Some(p),decode_simd_mem(p,arg,mode)==Some(input),!simd_mem_stores(mode),input.base+arg.offset+simd_mem_width(mode)<=p.store.memories[arg.memory as int].len(),
        simd_mem_load_result(p.store.memories[arg.memory as int],input.base+arg.offset,mode,input.vector)==Some(v),
    ensures mixed_mem_step(s,arg,mode)==MixedMemStep::Next(MixedMemFrame{pc:s.pc+1,locals:s.locals,stack:mixed_mem_prefix(s,mode).push(MixedMemValue::Vector(v)),store:s.store}),
{
    lemma_project_mixed_mem_decode(s,arg,mode,p,input);reveal(simd_memory_step);let next=simd_advance(p,input.prefix.push(SimdOperand::Vector(v)));
    lemma_mixed_mem_next(s,arg,mode,p,next);
}
}
