//! Connect admitted pure scalar reductions to the independent optimizer
//! state simulation. The reduction's *semantic* correctness is an explicit
//! premise, supplied separately by the source-rule/actual-selector cuts.
#[path="optimizer_state.rs"]
pub mod optimizer_state;
use vstd::prelude::*;
use optimizer_state::*;
use optimizer_state::optimizer_pending::*;

verus! {

pub ghost enum PureReduction {Constant(u64),Pass{right:bool,word:bool}}
pub open spec fn low_word(x:u64)->u64{x as u32 as u64}
pub open spec fn reduction_value(r:PureReduction,l:u64,b:u64)->u64{
    match r{PureReduction::Constant(n)=>n,PureReduction::Pass{right,word}=>{
        let x=if right{b}else{l};if word{low_word(x)}else{x}
    }}
}
pub open spec fn reduced_term(r:PureReduction,l:PureTerm,b:PureTerm)->PureTerm{
    match r{
        PureReduction::Constant(n)=>literal_term(n),
        PureReduction::Pass{right,word}=>{
            let t=if right{b}else{l};
            if word{unary_term(t,|v:u64|low_word(v))}else{t}
        },
    }
}
pub open spec fn reduced_reads(r:PureReduction,l:PureTerm,b:PureTerm)->Set<nat>{
    match r{PureReduction::Constant(_)=>Set::empty(),PureReduction::Pass{right,..}=>if right{b.reads}else{l.reads}}
}
pub proof fn lemma_reduced_term_sound(r:PureReduction,l:PureTerm,b:PureTerm,size:nat)
    requires term_sound(l,size),term_sound(b,size),
    ensures term_sound(reduced_term(r,l,b),size),reduced_term(r,l,b).reads==reduced_reads(r,l,b),
        forall |slots:Seq<u64>| slots.len()==size ==> (#[trigger] reduced_term(r,l,b).evaluate)(slots)
            ==reduction_value(r,(l.evaluate)(slots),(b.evaluate)(slots)),
{
    match r{
        PureReduction::Constant(n)=>{lemma_literal_term_sound(n,size);},
        PureReduction::Pass{right,word}=>{
            let t=if right{b}else{l};
            if word{lemma_unary_term_sound(t,|v:u64|low_word(v),size);}
        }
    }
}
pub open spec fn after_reduced_binary(s:PendingState,r:PureReduction)->PendingState{
    let p=after_pop(s);let q=after_pop(p);
    after_push(q,reduced_term(r,pop_term(p),pop_term(s)))
}
pub proof fn lemma_reduced_binary_observes(s:PendingState,r:PureReduction)
    requires state_sound(s),s.locals+2<=s.height,
    ensures state_sound(after_reduced_binary(s,r)),
        observation(after_reduced_binary(s,r))==observation(s).subrange(0,(s.height-2) as int)
            .push(reduction_value(r,observation(s)[(s.height-2) as int],observation(s).last())),
{
    let p=after_pop(s);let q=after_pop(p);let l=pop_term(p);let b=pop_term(s);
    let result=reduced_term(r,l,b);
    lemma_state_pop(s);lemma_state_pop(p);lemma_disjoint_after_pop(p,b);
    lemma_reduced_term_sound(r,l,b,s.slots.len());
    assert forall |d:nat| #[trigger] result.reads.contains(d) implies !pending_destination(q.pending,d) by {
        assert(l.reads.contains(d)||b.reads.contains(d));
    }
    lemma_state_push(q,result);
    assert(observation(q) =~= observation(s).subrange(0,(s.height-2) as int));
}

// A reduction that computes the same source operation on the actual two
// observed operands may discard pure dependencies, without altering any
// observed stack/local prefix. This does not assume all source operations
// are total; admission must be proved at the separate actual caller.
pub proof fn lemma_reduced_binary_refines_total_operation(s:PendingState,r:PureReduction,op:spec_fn(u64,u64)->u64)
    requires state_sound(s),s.locals+2<=s.height,
        reduction_value(r,observation(s)[(s.height-2) as int],observation(s).last())
        ==op(observation(s)[(s.height-2) as int],observation(s).last()),
    ensures state_sound(after_reduced_binary(s,r)),state_sound(defer_binary(s,op)),
        observation(after_reduced_binary(s,r))==observation(defer_binary(s,op)),
{
    lemma_reduced_binary_observes(s,r);lemma_defer_binary(s,op);
}

}
