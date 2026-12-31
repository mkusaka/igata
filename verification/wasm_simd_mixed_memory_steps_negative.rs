//! False mixed prefix SIMD memory projection contracts, not runtime defects.
mod wasm_simd_mixed_memory_steps;
use vstd::prelude::*;
use wasm_simd_mixed_memory_steps::*;
use wasm_simd_mixed_memory_steps::wasm_simd_memory::*;
use wasm_simd_mixed_memory_steps::wasm_simd_memory::wasm_simd_bytes::*;
use wasm_simd_mixed_memory_steps::wasm_simd_memory::wasm_simd_bytes::wasm_semantics::*;
verus! {
proof fn incorrect_mixed_mem_next_keeps_pc<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode,p:SimdFrame,next:SimdFrame)
    requires project_mixed_mem(s,mode)==Some(p),simd_memory_step(p,arg,mode)==SimdMemTransition::Next(next),
    ensures lift_mixed_mem_next(s,mode,next).unwrap().pc==s.pc,
{lemma_mixed_mem_next(s,arg,mode,p,next);}
proof fn incorrect_mixed_mem_next_changes_locals<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode,p:SimdFrame,next:SimdFrame)
    requires project_mixed_mem(s,mode)==Some(p),simd_memory_step(p,arg,mode)==SimdMemTransition::Next(next),
    ensures lift_mixed_mem_next(s,mode,next).unwrap().locals!=s.locals,
{lemma_mixed_mem_next(s,arg,mode,p,next);}
proof fn incorrect_mixed_mem_next_changes_opaque_prefix<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode,p:SimdFrame,next:SimdFrame,k:int,x:O)
    requires project_mixed_mem(s,mode)==Some(p),simd_memory_step(p,arg,mode)==SimdMemTransition::Next(next),0<=k<s.stack.len()-mixed_mem_count(mode),s.stack[k]==MixedMemValue::Opaque(x),
    ensures lift_mixed_mem_next(s,mode,next).unwrap().stack[k]!=MixedMemValue::Opaque(x),
{lemma_mixed_mem_next(s,arg,mode,p,next);}
proof fn incorrect_mixed_mem_next_changes_float_prefix<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode,p:SimdFrame,next:SimdFrame,k:int,x:u32)
    requires project_mixed_mem(s,mode)==Some(p),simd_memory_step(p,arg,mode)==SimdMemTransition::Next(next),0<=k<s.stack.len()-mixed_mem_count(mode),s.stack[k]==MixedMemValue::Float32(x),
    ensures lift_mixed_mem_next(s,mode,next).unwrap().stack[k]!=MixedMemValue::Float32(x),
{lemma_mixed_mem_next(s,arg,mode,p,next);}
proof fn incorrect_mixed_load_changes_store<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode,p:SimdFrame,next:SimdFrame)
    requires project_mixed_mem(s,mode)==Some(p),simd_memory_step(p,arg,mode)==SimdMemTransition::Next(next),!simd_mem_stores(mode),
    ensures lift_mixed_mem_next(s,mode,next).unwrap().store!=s.store,
{lemma_mixed_mem_next(s,arg,mode,p,next);}
proof fn incorrect_mixed_mem_oob_becomes_invalid<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode,p:SimdFrame,input:SimdMemInputs)
    requires project_mixed_mem(s,mode)==Some(p),decode_simd_mem(p,arg,mode)==Some(input),input.base+arg.offset+simd_mem_width(mode)>p.store.memories[arg.memory as int].len(),
    ensures mixed_mem_step(s,arg,mode)==MixedMemStep::Invalid,
{lemma_mixed_mem_oob(s,arg,mode,p,input);}
proof fn incorrect_mixed_oob_changes_store<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode,p:SimdFrame,input:SimdMemInputs)
    requires project_mixed_mem(s,mode)==Some(p),decode_simd_mem(p,arg,mode)==Some(input),input.base+arg.offset+simd_mem_width(mode)>p.store.memories[arg.memory as int].len(),
    ensures match mixed_mem_step(s,arg,mode){MixedMemStep::Trap(_,store)=>store!=s.store,_=>false},
{lemma_mixed_mem_oob(s,arg,mode,p,input);}
proof fn incorrect_mixed_mem_missing_operands_accepted<O>(s:MixedMemFrame<O>,arg:MemArg,mode:SimdMemMode)
    requires s.stack.len()<mixed_mem_count(mode),
    ensures mixed_mem_step(s,arg,mode)!=MixedMemStep::Invalid,
{lemma_mixed_mem_invalid(s,arg,mode);}
}
