//! Independent composition law over the exact finite resolved source chain.
//! Whole chain equals left prefix followed by right suffix from completed state;
//! any first failure short-circuits, and failure indices alone are rebased.
//! No validation, execution of native artifacts, GC allocation, or runtime claim.
#[path="wasm_simd_resolved_ref_memory_chain.rs"]
pub mod wasm_simd_resolved_ref_memory_chain;
use vstd::prelude::*;
use wasm_simd_resolved_ref_memory_chain::*;
use wasm_simd_resolved_ref_memory_chain::wasm_simd_mixed_typed_ref_steps::*;
verus! {
pub open spec fn chain_continue(left_result:ResolvedSourceChain,right:Seq<ResolvedSourceInstruction>,next_index:nat)->ResolvedSourceChain{
    match left_result{
        ResolvedSourceChain::Done(t)=>resolved_source_chain(t,right,next_index),
        _=>left_result,
    }
}
pub open spec fn chain_shift_failure(r:ResolvedSourceChain,delta:nat)->ResolvedSourceChain{
    match r{
        ResolvedSourceChain::Done(_)=>r,
        ResolvedSourceChain::MemoryTrap{at,before,memory_kind,store,heap}=>ResolvedSourceChain::MemoryTrap{at:at+delta,before,memory_kind,store,heap},
        ResolvedSourceChain::ReferenceTrap{at,before,ref_kind,store,heap}=>ResolvedSourceChain::ReferenceTrap{at:at+delta,before,ref_kind,store,heap},
        ResolvedSourceChain::Invalid{at,before}=>ResolvedSourceChain::Invalid{at:at+delta,before},
    }
}
pub proof fn lemma_chain_shift_index(s:ResolvedMixedRefState,ops:Seq<ResolvedSourceInstruction>,index:nat,delta:nat)
    ensures resolved_source_chain(s,ops,index+delta)==chain_shift_failure(resolved_source_chain(s,ops,index),delta),
    decreases ops.len(),
{
    if ops.len()>0{
        match resolved_source_step(s,ops[0]){
            ResolvedSourceStep::Next(mid)=>{
                lemma_chain_shift_index(mid,ops.subrange(1,ops.len() as int),index+1,delta);
            },
            _=>{},
        }
    }
}
pub proof fn lemma_chain_concat(s:ResolvedMixedRefState,left:Seq<ResolvedSourceInstruction>,right:Seq<ResolvedSourceInstruction>,index:nat)
    ensures resolved_source_chain(s,left+right,index)==chain_continue(resolved_source_chain(s,left,index),right,index+left.len()),
    decreases left.len(),
{
    let all=left+right;
    if left.len()==0{
        assert(all =~= right);
    }else{
        let tail=left.subrange(1,left.len() as int);
        assert(all[0]==left[0]);
        assert(all.subrange(1,all.len() as int) =~= tail+right);
        match resolved_source_step(s,left[0]){
            ResolvedSourceStep::Next(mid)=>{
                lemma_chain_concat(mid,tail,right,index+1);
                assert(index+1+tail.len()==index+left.len());
            },
            _=>{},
        }
    }
}
pub proof fn lemma_concat_left_failure(s:ResolvedMixedRefState,left:Seq<ResolvedSourceInstruction>,right:Seq<ResolvedSourceInstruction>,index:nat,failure:ResolvedSourceChain)
    requires resolved_source_chain(s,left,index)==failure,resolved_chain_failure(failure).is_some(),
    ensures resolved_source_chain(s,left+right,index)==failure,
{
    lemma_chain_concat(s,left,right,index);
}
pub proof fn lemma_concat_right_local(s:ResolvedMixedRefState,left:Seq<ResolvedSourceInstruction>,right:Seq<ResolvedSourceInstruction>,index:nat,mid:ResolvedMixedRefState)
    requires resolved_source_chain(s,left,index)==ResolvedSourceChain::Done(mid),
    ensures resolved_source_chain(s,left+right,index)==chain_shift_failure(resolved_source_chain(mid,right,0),index+left.len()),
{
    lemma_chain_concat(s,left,right,index);
    lemma_chain_shift_index(mid,right,0,index+left.len());
}
pub proof fn lemma_concat_right_failure(s:ResolvedMixedRefState,left:Seq<ResolvedSourceInstruction>,right:Seq<ResolvedSourceInstruction>,index:nat,mid:ResolvedMixedRefState,r:ResolvedSourceChain)
    requires resolved_mixed_ref_wf(s),resolved_source_chain(s,left,index)==ResolvedSourceChain::Done(mid),resolved_source_chain(mid,right,0)==r,resolved_chain_failure(r).is_some(),
    ensures ({
        let p=resolved_chain_failure(r).unwrap();
        let joined=resolved_source_chain(s,left+right,index);
        resolved_chain_failure(joined)==Some((index+left.len()+p.0,p.1))
        &&p.0<right.len()
        &&p.1.frame.pc==mid.frame.pc+p.0
        &&p.1.heap==s.heap&&p.1.frame.locals==s.frame.locals
        &&resolved_source_chain(s,left+right.subrange(0,p.0 as int),index)==ResolvedSourceChain::Done(p.1)
        &&match joined{
            ResolvedSourceChain::MemoryTrap{store,heap,..}|ResolvedSourceChain::ReferenceTrap{store,heap,..}=>store==p.1.frame.store&&heap==p.1.heap,
            _=>true,
        }
    }),
{
    lemma_resolved_chain_success(s,left,index,mid);
    lemma_resolved_chain_failure_prefix(mid,right,0,r);
    let p=resolved_chain_failure(r).unwrap();
    let right_prefix=right.subrange(0,p.0 as int);
    lemma_concat_right_local(s,left,right,index,mid);
    lemma_chain_concat(s,left,right_prefix,index);
    lemma_chain_shift_index(mid,right_prefix,0,index+left.len());
    match r{
        ResolvedSourceChain::Done(_)=>{assert(false);},
        _=>{},
    }
}
pub open spec fn concat_witness_left()->Seq<ResolvedSourceInstruction>{chain_witness_ops().subrange(0,1)}
pub open spec fn concat_witness_right()->Seq<ResolvedSourceInstruction>{chain_witness_ops().subrange(1,2)}
pub proof fn lemma_concat_witness(index:nat,suffix:Seq<ResolvedSourceInstruction>)
    ensures ({
        let s=chain_witness_start();let mid=chain_witness_before();
        let left=concat_witness_left();let right=concat_witness_right();
        let joined=resolved_source_chain(s,left+right,index);
        let failure=(ResolvedSourceChain::ReferenceTrap{at:index+1,before:mid,ref_kind:wasm_simd_resolved_ref_memory_chain::wasm_simd_mixed_typed_ref_steps::wasm_gc_refs::GcTrap::CastFailure,store:mid.frame.store,heap:s.heap});
        resolved_source_chain(s,left,index)==ResolvedSourceChain::Done(mid)
        &&resolved_chain_failure(resolved_source_chain(mid,right,0))==Some((0nat,mid))
        &&joined==failure
        &&resolved_source_chain(s,(left+right)+suffix,index)==failure
        &&mid.frame.store!=s.frame.store
    }),
{
    lemma_chain_earlier_write_witness();
    let s=chain_witness_start();let mid=chain_witness_before();
    let left=concat_witness_left();let right=concat_witness_right();
    assert(left+right =~= chain_witness_ops());
    lemma_chain_shift_index(s,left,0,index);
    lemma_chain_shift_index(s,left+right,0,index);
    lemma_concat_right_local(s,left,right,index,mid);
    let failure=resolved_source_chain(s,left+right,index);
    lemma_concat_left_failure(s,left+right,suffix,index,failure);
    reveal_with_fuel(resolved_source_chain,2);
}
}
