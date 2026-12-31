//! False composition laws and concrete left-write/right-failure witnesses.
mod wasm_simd_resolved_ref_memory_concat;
use vstd::prelude::*;
use wasm_simd_resolved_ref_memory_concat::*;
use wasm_simd_resolved_ref_memory_concat::wasm_simd_resolved_ref_memory_chain::*;
use wasm_simd_resolved_ref_memory_concat::wasm_simd_resolved_ref_memory_chain::wasm_simd_mixed_typed_ref_steps::*;
verus! {
proof fn incorrect_right_failure_index_is_local()
    ensures match resolved_source_chain(chain_witness_start(),concat_witness_left()+concat_witness_right(),10){ResolvedSourceChain::ReferenceTrap{at,..}=>at==0,_=>false},
{lemma_concat_witness(10,Seq::empty());}
proof fn incorrect_right_failure_index_ignores_left_length()
    ensures match resolved_source_chain(chain_witness_start(),concat_witness_left()+concat_witness_right(),10){ResolvedSourceChain::ReferenceTrap{at,..}=>at==10,_=>false},
{lemma_concat_witness(10,Seq::empty());}
proof fn incorrect_right_failure_rolls_back_left_write()
    ensures match resolved_source_chain(chain_witness_start(),concat_witness_left()+concat_witness_right(),10){ResolvedSourceChain::ReferenceTrap{store,..}=>store==chain_witness_start().frame.store,_=>false},
{lemma_concat_witness(10,Seq::empty());}
proof fn incorrect_failed_left_executes_suffix()
    ensures match resolved_source_chain(chain_witness_start(),(concat_witness_left()+concat_witness_right())+concat_witness_left(),10){ResolvedSourceChain::Done(_)=>true,_=>false},
{lemma_concat_witness(10,concat_witness_left());}
proof fn incorrect_failed_left_moves_failure_index()
    ensures match resolved_source_chain(chain_witness_start(),(concat_witness_left()+concat_witness_right())+concat_witness_left(),10){ResolvedSourceChain::ReferenceTrap{at,..}=>at==12,_=>false},
{lemma_concat_witness(10,concat_witness_left());}
proof fn incorrect_rebase_mutates_before_state()
    ensures match chain_shift_failure(resolved_source_chain(chain_witness_start(),concat_witness_left()+concat_witness_right(),10),3){ResolvedSourceChain::ReferenceTrap{before,..}=>before==chain_witness_start(),_=>false},
{lemma_concat_witness(10,Seq::empty());}
proof fn incorrect_right_failure_prefix_is_not_completed(s:ResolvedMixedRefState,left:Seq<ResolvedSourceInstruction>,right:Seq<ResolvedSourceInstruction>,index:nat,mid:ResolvedMixedRefState,r:ResolvedSourceChain)
    requires resolved_mixed_ref_wf(s),resolved_source_chain(s,left,index)==ResolvedSourceChain::Done(mid),resolved_source_chain(mid,right,0)==r,resolved_chain_failure(r).is_some(),
    ensures ({let p=resolved_chain_failure(r).unwrap();resolved_source_chain(s,left+right.subrange(0,p.0 as int),index)!=ResolvedSourceChain::Done(p.1)}),
{lemma_concat_right_failure(s,left,right,index,mid,r);}
}
