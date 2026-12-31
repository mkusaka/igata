//! False resolved-heap mixed typed ref source projection contracts.
mod wasm_simd_mixed_typed_ref_steps;
use vstd::prelude::*;
use wasm_simd_mixed_typed_ref_steps::*;
use wasm_simd_mixed_typed_ref_steps::wasm_gc_refs::*;
use wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::*;
use wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::wasm_simd_memory::*;
use wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::wasm_simd_memory::wasm_simd_bytes::*;
use wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::wasm_simd_memory::wasm_simd_bytes::wasm_semantics::*;
verus! {
proof fn incorrect_typed_memory_breaks_reference_wf(s:ResolvedMixedRefState,arg:MemArg,mode:SimdMemMode,p:SimdFrame,next:SimdFrame)
    requires resolved_mixed_ref_wf(s),project_mixed_mem(s.frame,mode)==Some(p),simd_memory_step(p,arg,mode)==SimdMemTransition::Next(next),
    ensures !resolved_mixed_ref_wf(ResolvedMixedRefState{frame:lift_mixed_mem_next(s.frame,mode,next).unwrap(),heap:s.heap}),
{lemma_resolved_refs_memory_preserved(s,arg,mode,p,next);lemma_mixed_mem_next(s.frame,arg,mode,p,next);}
proof fn incorrect_typed_memory_changes_reference_identity(s:ResolvedMixedRefState,arg:MemArg,mode:SimdMemMode,p:SimdFrame,next:SimdFrame,k:int,slot:ResolvedRefSlot)
    requires resolved_mixed_ref_wf(s),project_mixed_mem(s.frame,mode)==Some(p),simd_memory_step(p,arg,mode)==SimdMemTransition::Next(next),0<=k<s.frame.stack.len()-mixed_mem_count(mode),s.frame.stack[k]==MixedMemValue::Opaque(slot),
    ensures lift_mixed_mem_next(s.frame,mode,next).unwrap().stack[k]!=MixedMemValue::Opaque(slot),
{lemma_resolved_refs_memory_preserved(s,arg,mode,p,next);lemma_mixed_mem_next(s.frame,arg,mode,p,next);}
proof fn incorrect_typed_oob_changes_heap(s:ResolvedMixedRefState,arg:MemArg,mode:SimdMemMode,p:SimdFrame,input:SimdMemInputs)
    requires project_mixed_mem(s.frame,mode)==Some(p),decode_simd_mem(p,arg,mode)==Some(input),input.base+arg.offset+simd_mem_width(mode)>p.store.memories[arg.memory as int].len(),
    ensures match resolved_mixed_memory_step(s,arg,mode){ResolvedMixedMemStep::Trap(_,_,heap)=>heap!=s.heap,_=>false},
{lemma_resolved_refs_memory_oob(s,arg,mode,p,input);}
proof fn incorrect_ref_test_result_flips(s:ResolvedMixedRefState,slot:ResolvedRefSlot,target:GcRefType)
    requires resolved_mixed_ref_wf(s),s.frame.stack.len()>0,s.frame.stack.last()==MixedMemValue::Opaque(slot),gc_ref_type_valid(s.heap,target),
    ensures resolved_ref_step(s,MixedRefInstruction::Test(target))==MixedRefStep::Next(resolved_ref_next(s,MixedMemValue::Int(Value::I32(if gc_matches(s.heap,slot.reference,target){0u32}else{1u32})))),
{lemma_resolved_ref_test(s,slot,target);let v=if gc_matches(s.heap,slot.reference,target){1u32}else{0u32};lemma_resolved_ref_next_wf(s,MixedMemValue::Int(Value::I32(v)));}
proof fn incorrect_ref_test_changes_memory(s:ResolvedMixedRefState,slot:ResolvedRefSlot,target:GcRefType)
    requires resolved_mixed_ref_wf(s),s.frame.stack.len()>0,s.frame.stack.last()==MixedMemValue::Opaque(slot),gc_ref_type_valid(s.heap,target),
    ensures match resolved_ref_step(s,MixedRefInstruction::Test(target)){MixedRefStep::Next(m)=>m.frame.store!=s.frame.store,_=>false},
{lemma_resolved_ref_test(s,slot,target);}
proof fn incorrect_ref_cast_replaces_identity(s:ResolvedMixedRefState,slot:ResolvedRefSlot,target:GcRefType)
    requires resolved_mixed_ref_wf(s),s.frame.stack.len()>0,s.frame.stack.last()==MixedMemValue::Opaque(slot),gc_matches(s.heap,slot.reference,target),
    ensures match resolved_ref_step(s,MixedRefInstruction::Cast(target)){MixedRefStep::Next(m)=>m.frame.stack.last()!=MixedMemValue::Opaque(ResolvedRefSlot{reference:slot.reference,ty:target}),_=>false},
{lemma_resolved_ref_cast(s,slot,target);}
proof fn incorrect_ref_cast_failure_is_invalid(s:ResolvedMixedRefState,slot:ResolvedRefSlot,target:GcRefType)
    requires resolved_mixed_ref_wf(s),s.frame.stack.len()>0,s.frame.stack.last()==MixedMemValue::Opaque(slot),gc_ref_type_valid(s.heap,target),!gc_matches(s.heap,slot.reference,target),
    ensures resolved_ref_step(s,MixedRefInstruction::Cast(target))==MixedRefStep::Invalid,
{lemma_resolved_ref_cast_failure(s,slot,target);}
proof fn incorrect_ref_cast_failure_changes_heap_or_store(s:ResolvedMixedRefState,slot:ResolvedRefSlot,target:GcRefType)
    requires resolved_mixed_ref_wf(s),s.frame.stack.len()>0,s.frame.stack.last()==MixedMemValue::Opaque(slot),gc_ref_type_valid(s.heap,target),!gc_matches(s.heap,slot.reference,target),
    ensures match resolved_ref_step(s,MixedRefInstruction::Cast(target)){MixedRefStep::Trap(_,store,heap)=>store!=s.frame.store||heap!=s.heap,_=>false},
{lemma_resolved_ref_cast_failure(s,slot,target);}
proof fn incorrect_declared_ref_mismatch_allowed(s:ResolvedMixedRefState,slot:ResolvedRefSlot,op:MixedRefInstruction)
    requires s.frame.stack.len()>0,s.frame.stack.last()==MixedMemValue::Opaque(slot),!gc_matches(s.heap,slot.reference,slot.ty),
    ensures resolved_ref_step(s,op)!=MixedRefStep::Invalid,
{lemma_resolved_ref_declared_mismatch_invalid(s,slot,op);}
}
