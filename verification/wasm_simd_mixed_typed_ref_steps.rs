//! Independent resolved GC typed-ref slot projection with mixed SIMD memory.
//! Takes already resolved heap/type identity predicates, not Wasm validation,
//! actual native ref representations/allocation or Instance refinement.
#[path="wasm_simd_mixed_memory_steps.rs"]
pub mod wasm_simd_mixed_memory_steps;
#[path="wasm_gc_refs.rs"]
pub mod wasm_gc_refs;
use vstd::prelude::*;
use wasm_simd_mixed_memory_steps::*;
use wasm_simd_mixed_memory_steps::wasm_simd_memory::*;
use wasm_simd_mixed_memory_steps::wasm_simd_memory::wasm_simd_bytes::*;
use wasm_simd_mixed_memory_steps::wasm_simd_memory::wasm_simd_bytes::wasm_semantics::*;
use wasm_gc_refs::*;
verus! {
pub ghost struct ResolvedRefSlot{pub reference:GcRef,pub ty:GcRefType}
pub ghost struct ResolvedMixedRefState{pub frame:MixedMemFrame<ResolvedRefSlot>,pub heap:GcHeap}
pub ghost enum ResolvedMixedMemStep{Next(ResolvedMixedRefState),Trap(TrapKind,Store,GcHeap),Invalid}
pub ghost enum MixedRefInstruction{Test(GcRefType),Cast(GcRefType)}
pub ghost enum MixedRefStep{Next(ResolvedMixedRefState),Trap(GcTrap,Store,GcHeap),Invalid}
pub open spec fn resolved_slot_matches(heap:GcHeap,x:MixedMemValue<ResolvedRefSlot>)->bool{
    match x{MixedMemValue::Opaque(slot)=>gc_ref_valid(heap,slot.reference)&&gc_ref_type_valid(heap,slot.ty)&&gc_matches(heap,slot.reference,slot.ty),_=>true}
}
pub open spec fn resolved_mixed_ref_wf(s:ResolvedMixedRefState)->bool{
    (forall |k:int|0<=k<s.frame.stack.len()==>resolved_slot_matches(s.heap,#[trigger] s.frame.stack[k]))&&
    (forall |k:int|0<=k<s.frame.locals.len()==>resolved_slot_matches(s.heap,#[trigger] s.frame.locals[k]))
}
pub open spec fn resolved_mixed_memory_step(s:ResolvedMixedRefState,arg:MemArg,mode:SimdMemMode)->ResolvedMixedMemStep{
    match mixed_mem_step(s.frame,arg,mode){MixedMemStep::Invalid=>ResolvedMixedMemStep::Invalid,
        MixedMemStep::Trap(kind,store)=>ResolvedMixedMemStep::Trap(kind,store,s.heap),
        MixedMemStep::Next(frame)=>ResolvedMixedMemStep::Next(ResolvedMixedRefState{frame,heap:s.heap}),
    }
}
pub proof fn lemma_resolved_refs_memory_preserved(s:ResolvedMixedRefState,arg:MemArg,mode:SimdMemMode,p:SimdFrame,next:SimdFrame)
    requires resolved_mixed_ref_wf(s),project_mixed_mem(s.frame,mode)==Some(p),simd_memory_step(p,arg,mode)==SimdMemTransition::Next(next),
    ensures ({let frame=lift_mixed_mem_next(s.frame,mode,next).unwrap();let m=ResolvedMixedRefState{frame,heap:s.heap};
        resolved_mixed_memory_step(s,arg,mode)==ResolvedMixedMemStep::Next(m)&&resolved_mixed_ref_wf(m)&&m.heap==s.heap&&m.frame.locals==s.frame.locals&&m.frame.store==next.store&&
        forall |k:int|0<=k<s.frame.stack.len()-mixed_mem_count(mode)==>#[trigger] m.frame.stack[k]==s.frame.stack[k]}),
{
    lemma_mixed_mem_next(s.frame,arg,mode,p,next);lemma_project_mixed_mem_shape(s.frame,mode,p);lemma_projected_simd_mem_next_shape(p,arg,mode,next);let frame=lift_mixed_mem_next(s.frame,mode,next).unwrap();let m=ResolvedMixedRefState{frame,heap:s.heap};let n=mixed_mem_count(mode);
    assert forall |k:int|0<=k<m.frame.locals.len() implies resolved_slot_matches(m.heap,#[trigger] m.frame.locals[k]) by{assert(m.frame.locals[k]==s.frame.locals[k]);}
    assert forall |k:int|0<=k<m.frame.stack.len() implies resolved_slot_matches(m.heap,#[trigger] m.frame.stack[k]) by{
        if k<s.frame.stack.len()-n{assert(m.frame.stack[k]==s.frame.stack[k]);}
        else{assert(!simd_mem_stores(mode));assert(k==m.frame.stack.len()-1);assert(next.stack.len()==1);match next.stack[0]{SimdOperand::Vector(v)=>{assert(m.frame.stack[k]==MixedMemValue::Vector(v));},_=>{assert(false);}}}
    }
}
pub proof fn lemma_resolved_refs_memory_oob(s:ResolvedMixedRefState,arg:MemArg,mode:SimdMemMode,p:SimdFrame,input:SimdMemInputs)
    requires project_mixed_mem(s.frame,mode)==Some(p),decode_simd_mem(p,arg,mode)==Some(input),input.base+arg.offset+simd_mem_width(mode)>p.store.memories[arg.memory as int].len(),
    ensures resolved_mixed_memory_step(s,arg,mode)==ResolvedMixedMemStep::Trap(TrapKind::MemoryOutOfBounds,s.frame.store,s.heap),
{lemma_mixed_mem_oob(s.frame,arg,mode,p,input);}
pub open spec fn resolved_ref_next(s:ResolvedMixedRefState,out:MixedMemValue<ResolvedRefSlot>)->ResolvedMixedRefState{
    ResolvedMixedRefState{frame:MixedMemFrame{pc:s.frame.pc+1,stack:s.frame.stack.subrange(0,(s.frame.stack.len()-1) as int).push(out),..s.frame},heap:s.heap}
}
pub open spec fn resolved_ref_step(s:ResolvedMixedRefState,op:MixedRefInstruction)->MixedRefStep{
    if s.frame.stack.len()==0{MixedRefStep::Invalid}else{match s.frame.stack.last(){
        MixedMemValue::Opaque(slot)=>if !gc_matches(s.heap,slot.reference,slot.ty){MixedRefStep::Invalid}else{match op{
            MixedRefInstruction::Test(target)=>match gc_ref_test(s.heap,slot.reference,target){
                GcIntOutcome::Value(v)=>MixedRefStep::Next(resolved_ref_next(s,MixedMemValue::Int(Value::I32(v)))),
                GcIntOutcome::Trap(kind)=>MixedRefStep::Trap(kind,s.frame.store,s.heap),GcIntOutcome::Invalid=>MixedRefStep::Invalid,
            },
            MixedRefInstruction::Cast(target)=>match gc_ref_cast(s.heap,slot.reference,target){
                GcCastOutcome::Value(r)=>MixedRefStep::Next(resolved_ref_next(s,MixedMemValue::Opaque(ResolvedRefSlot{reference:r,ty:target}))),
                GcCastOutcome::Trap(kind)=>MixedRefStep::Trap(kind,s.frame.store,s.heap),GcCastOutcome::Invalid=>MixedRefStep::Invalid,
            },
        }},_=>MixedRefStep::Invalid,
    }}
}
pub proof fn lemma_resolved_ref_next_wf(s:ResolvedMixedRefState,out:MixedMemValue<ResolvedRefSlot>)
    requires resolved_mixed_ref_wf(s),s.frame.stack.len()>0,resolved_slot_matches(s.heap,out),
    ensures ({let m=resolved_ref_next(s,out);resolved_mixed_ref_wf(m)&&m.heap==s.heap&&m.frame.store==s.frame.store&&m.frame.locals==s.frame.locals&&m.frame.pc==s.frame.pc+1&&m.frame.stack.len()==s.frame.stack.len()&&m.frame.stack.last()==out&&forall |k:int|0<=k<s.frame.stack.len()-1==>#[trigger] m.frame.stack[k]==s.frame.stack[k]}),
{
    let m=resolved_ref_next(s,out);let prefix=s.frame.stack.subrange(0,(s.frame.stack.len()-1) as int);
    assert forall |k:int|0<=k<s.frame.stack.len()-1 implies #[trigger] m.frame.stack[k]==s.frame.stack[k] by{assert(m.frame.stack[k]==prefix[k]);}
    assert forall |k:int|0<=k<m.frame.stack.len() implies resolved_slot_matches(m.heap,#[trigger] m.frame.stack[k]) by{if k<s.frame.stack.len()-1{assert(m.frame.stack[k]==s.frame.stack[k]);}else{assert(k==m.frame.stack.len()-1&&m.frame.stack[k]==out);}}
}
pub proof fn lemma_resolved_ref_test(s:ResolvedMixedRefState,slot:ResolvedRefSlot,target:GcRefType)
    requires resolved_mixed_ref_wf(s),s.frame.stack.len()>0,s.frame.stack.last()==MixedMemValue::Opaque(slot),gc_ref_type_valid(s.heap,target),
    ensures ({let v=if gc_matches(s.heap,slot.reference,target){1u32}else{0u32};let m=resolved_ref_next(s,MixedMemValue::Int(Value::I32(v)));
        resolved_ref_step(s,MixedRefInstruction::Test(target))==MixedRefStep::Next(m)&&resolved_mixed_ref_wf(m)&&m.heap==s.heap&&m.frame.store==s.frame.store&&m.frame.locals==s.frame.locals&&m.frame.pc==s.frame.pc+1}),
{
    assert(resolved_slot_matches(s.heap,s.frame.stack.last()));assert(gc_matches(s.heap,slot.reference,slot.ty));
    let v=if gc_matches(s.heap,slot.reference,target){1u32}else{0u32};lemma_resolved_ref_next_wf(s,MixedMemValue::Int(Value::I32(v)));
}
pub proof fn lemma_resolved_ref_cast(s:ResolvedMixedRefState,slot:ResolvedRefSlot,target:GcRefType)
    requires resolved_mixed_ref_wf(s),s.frame.stack.len()>0,s.frame.stack.last()==MixedMemValue::Opaque(slot),gc_matches(s.heap,slot.reference,target),
    ensures ({let m=resolved_ref_next(s,MixedMemValue::Opaque(ResolvedRefSlot{reference:slot.reference,ty:target}));resolved_ref_step(s,MixedRefInstruction::Cast(target))==MixedRefStep::Next(m)&&resolved_mixed_ref_wf(m)&&m.heap==s.heap&&m.frame.store==s.frame.store&&m.frame.locals==s.frame.locals&&m.frame.pc==s.frame.pc+1}),
{
    assert(resolved_slot_matches(s.heap,s.frame.stack.last()));assert(gc_matches(s.heap,slot.reference,slot.ty));lemma_resolved_ref_next_wf(s,MixedMemValue::Opaque(ResolvedRefSlot{reference:slot.reference,ty:target}));
}
pub proof fn lemma_resolved_ref_cast_failure(s:ResolvedMixedRefState,slot:ResolvedRefSlot,target:GcRefType)
    requires resolved_mixed_ref_wf(s),s.frame.stack.len()>0,s.frame.stack.last()==MixedMemValue::Opaque(slot),gc_ref_type_valid(s.heap,target),!gc_matches(s.heap,slot.reference,target),
    ensures resolved_ref_step(s,MixedRefInstruction::Cast(target))==MixedRefStep::Trap(GcTrap::CastFailure,s.frame.store,s.heap),
{assert(resolved_slot_matches(s.heap,s.frame.stack.last()));assert(gc_matches(s.heap,slot.reference,slot.ty));}
pub proof fn lemma_resolved_ref_declared_mismatch_invalid(s:ResolvedMixedRefState,slot:ResolvedRefSlot,op:MixedRefInstruction)
    requires s.frame.stack.len()>0,s.frame.stack.last()==MixedMemValue::Opaque(slot),!gc_matches(s.heap,slot.reference,slot.ty),
    ensures resolved_ref_step(s,op)==MixedRefStep::Invalid,
{}
}
