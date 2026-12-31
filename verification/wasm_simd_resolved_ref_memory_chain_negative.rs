//! False finite resolved ref/memory source composition contracts, including
//! concrete earlier write followed by ref.cast failure (no rollback).
mod wasm_simd_resolved_ref_memory_chain;
use vstd::prelude::*;
use wasm_simd_resolved_ref_memory_chain::*;
use wasm_simd_resolved_ref_memory_chain::wasm_simd_mixed_typed_ref_steps::*;
use wasm_simd_resolved_ref_memory_chain::wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::*;
verus! {
proof fn incorrect_chain_success_wrong_pc(s:ResolvedMixedRefState,ops:Seq<ResolvedSourceInstruction>,index:nat,t:ResolvedMixedRefState)
    requires resolved_mixed_ref_wf(s),resolved_source_chain(s,ops,index)==ResolvedSourceChain::Done(t),
    ensures t.frame.pc!=s.frame.pc+ops.len(),
{lemma_resolved_chain_success(s,ops,index,t);}
proof fn incorrect_chain_success_changes_heap(s:ResolvedMixedRefState,ops:Seq<ResolvedSourceInstruction>,index:nat,t:ResolvedMixedRefState)
    requires resolved_mixed_ref_wf(s),resolved_source_chain(s,ops,index)==ResolvedSourceChain::Done(t),
    ensures t.heap!=s.heap,
{lemma_resolved_chain_success(s,ops,index,t);}
proof fn incorrect_chain_success_changes_locals(s:ResolvedMixedRefState,ops:Seq<ResolvedSourceInstruction>,index:nat,t:ResolvedMixedRefState)
    requires resolved_mixed_ref_wf(s),resolved_source_chain(s,ops,index)==ResolvedSourceChain::Done(t),
    ensures t.frame.locals!=s.frame.locals,
{lemma_resolved_chain_success(s,ops,index,t);}
proof fn incorrect_chain_refonly_changes_store(s:ResolvedMixedRefState,ops:Seq<ResolvedSourceInstruction>,index:nat,t:ResolvedMixedRefState)
    requires resolved_mixed_ref_wf(s),resolved_source_chain(s,ops,index)==ResolvedSourceChain::Done(t),resolved_chain_only_refs(ops),
    ensures t.frame.store!=s.frame.store,
{lemma_resolved_chain_success(s,ops,index,t);}
proof fn incorrect_chain_protected_identity_changes(s:ResolvedMixedRefState,ops:Seq<ResolvedSourceInstruction>,index:nat,t:ResolvedMixedRefState,prefix:nat,k:int,slot:ResolvedRefSlot)
    requires resolved_mixed_ref_wf(s),resolved_source_chain(s,ops,index)==ResolvedSourceChain::Done(t),resolved_chain_prefix_safe(s,ops,prefix),0<=k<prefix,s.frame.stack[k]==MixedMemValue::Opaque(slot),
    ensures t.frame.stack[k]!=MixedMemValue::Opaque(slot),
{lemma_resolved_chain_prefix(s,ops,index,t,prefix);}
proof fn incorrect_chain_failure_prefix_not_completed(s:ResolvedMixedRefState,ops:Seq<ResolvedSourceInstruction>,index:nat,r:ResolvedSourceChain)
    requires resolved_mixed_ref_wf(s),resolved_source_chain(s,ops,index)==r,resolved_chain_failure(r).is_some(),
    ensures ({let pair=resolved_chain_failure(r).unwrap();resolved_source_chain(s,ops.subrange(0,(pair.0-index) as int),index)!=ResolvedSourceChain::Done(pair.1)}),
{lemma_resolved_chain_failure_prefix(s,ops,index,r);}
proof fn incorrect_concrete_failed_cast_rolls_back_store()
    ensures match resolved_source_chain(chain_witness_start(),chain_witness_ops(),0){ResolvedSourceChain::ReferenceTrap{store,..}=>store==chain_witness_start().frame.store,_=>false},
{lemma_chain_earlier_write_witness();}
proof fn incorrect_concrete_failure_index_not_one()
    ensures match resolved_source_chain(chain_witness_start(),chain_witness_ops(),0){ResolvedSourceChain::ReferenceTrap{at,..}=>at!=1,_=>false},
{lemma_chain_earlier_write_witness();}
proof fn incorrect_concrete_failure_loses_reference_identity()
    ensures match resolved_source_chain(chain_witness_start(),chain_witness_ops(),0){ResolvedSourceChain::ReferenceTrap{before,..}=>before.frame.stack.last()!=MixedMemValue::Opaque(chain_witness_slot()),_=>false},
{lemma_chain_earlier_write_witness();}
}
