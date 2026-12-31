//! Independent deferred scalar optimizer state simulation. The observable
//! stack prefix is the materialization of all pending pure terms. The
//! executable compiler must still establish this relation at every callsite.
#[path="optimizer_pending.rs"]
pub mod optimizer_pending;
use vstd::prelude::*;
use optimizer_pending::*;

verus! {

pub ghost struct PendingState {
    pub slots:Seq<u64>,
    pub pending:Seq<Pending>,
    pub height:nat,
    pub locals:nat,
}
pub open spec fn state_sound(s:PendingState)->bool {
    s.height<=s.slots.len()&&s.locals+s.pending.len()<=s.height
    &&pending_suffix_shape(s.pending,s.height)&&pending_sound(s.pending,s.slots.len())
}
pub open spec fn observation(s:PendingState)->Seq<u64> {
    flush_pending(s.pending,s.slots).subrange(0,s.height as int)
}
pub open spec fn pop_term(s:PendingState)->PureTerm {
    if s.pending.len()>0 {s.pending.last().term}else{slot_term((s.height-1) as nat)}
}
pub open spec fn after_pop(s:PendingState)->PendingState {
    PendingState{pending:pending_prefix(s.pending),height:(s.height-1) as nat,..s}
}
pub open spec fn after_push(s:PendingState,term:PureTerm)->PendingState {
    PendingState{pending:s.pending.push(Pending{dst:s.height,term}),height:s.height+1,..s}
}
pub open spec fn materialize(s:PendingState)->PendingState {
    PendingState{slots:flush_pending(s.pending,s.slots),pending:Seq::empty(),..s}
}

pub proof fn lemma_state_pop(s:PendingState)
    requires state_sound(s),s.locals<s.height,
    ensures state_sound(after_pop(s)),
        term_sound(pop_term(s),s.slots.len()),
        reads_untouched_by_pending(pop_term(s),after_pop(s).pending),
        observation(s).len()==s.height,
        observation(s).last()==(pop_term(s).evaluate)(s.slots),
        observation(after_pop(s))==observation(s).subrange(0,(s.height-1) as int),
{
    let after=after_pop(s);let before_obs=observation(s);let post_obs=observation(after);
    lemma_flush_snapshot(s.pending,s.slots);
    if s.pending.len()==0{
        lemma_slot_term_sound((s.height-1) as nat,s.slots.len());
        assert(pending_prefix(s.pending)==s.pending);
    }else{
        lemma_pending_pop_sound(s.pending,s.slots.len());
        lemma_suffix_pop(s.pending,s.height);
        lemma_flush_snapshot(after.pending,s.slots);
        let i=s.pending.len() as int-1;let top=s.pending[i];
        assert(top==s.pending.last()&&top.dst==(s.height-1) as nat);
        assert(flush_pending(s.pending,s.slots)[top.dst as int]==(top.term.evaluate)(s.slots));
        assert forall |d:int| 0<=d<after.height implies #[trigger] post_obs[d]==before_obs[d] by {
            if pending_destination(after.pending,d as nat){
                let j=choose |j:int| 0<=j<after.pending.len()&&after.pending[j].dst==d;
                assert(after.pending[j]==s.pending[j]);
                assert(flush_pending(after.pending,s.slots)[d]==(after.pending[j].term.evaluate)(s.slots));
                assert(flush_pending(s.pending,s.slots)[d]==(s.pending[j].term.evaluate)(s.slots));
            }else{
                assert forall |j:int| 0<=j<s.pending.len() implies #[trigger] s.pending[j].dst!=d by {
                    if j<i{assert(after.pending[j]==s.pending[j]);}else{assert(j==i);}
                }
                assert(!pending_destination(s.pending,d as nat));
            }
        }
    }
    assert(post_obs =~= before_obs.subrange(0,(s.height-1) as int));
}

// A term can be admitted only after deriving a true read-disjointness
// condition with the still-pending lower stack suffix.
pub proof fn lemma_state_push(s:PendingState,term:PureTerm)
    requires state_sound(s),s.height<s.slots.len(),term_sound(term,s.slots.len()),reads_untouched_by_pending(term,s.pending),
    ensures state_sound(after_push(s,term)),
        observation(after_push(s,term))==observation(s).push((term.evaluate)(s.slots)),
{
    let next=Pending{dst:s.height,term};let after=after_push(s,term);
    assert forall |i:int| 0<=i<s.pending.len() implies #[trigger] s.pending[i].dst<next.dst&&!term.reads.contains(s.pending[i].dst) by {
        assert(s.pending[i].dst==((s.height as int)-(s.pending.len() as int)+i) as nat);
        if term.reads.contains(s.pending[i].dst){assert(pending_destination(s.pending,s.pending[i].dst));}
    }
    lemma_pending_push_sound(s.pending,next,s.slots.len());
    lemma_suffix_push(s.pending,s.height,term);
    lemma_flush_snapshot(s.pending,s.slots);lemma_flush_snapshot(after.pending,s.slots);
    let before_obs=observation(s);let post_obs=observation(after);
    let last=s.pending.len() as int;
    assert(after.pending[last]==next);
    assert(flush_pending(after.pending,after.slots)[after.pending[last].dst as int]==(after.pending[last].term.evaluate)(after.slots));
    assert(post_obs[s.height as int]==(term.evaluate)(s.slots));
    assert forall |d:int| 0<=d<s.height implies #[trigger] post_obs[d]==before_obs[d] by {
        if pending_destination(s.pending,d as nat){
            let j=choose |j:int| 0<=j<s.pending.len()&&s.pending[j].dst==d;
            assert(after.pending[j]==s.pending[j]);
        }else{
            assert forall |j:int| 0<=j<after.pending.len() implies #[trigger] after.pending[j].dst!=d by {
                if j<s.pending.len(){assert(after.pending[j]==s.pending[j]);}else{assert(j==s.pending.len());}
            }
            assert(!pending_destination(after.pending,d as nat));
        }
    }
    assert(post_obs =~= before_obs.push((term.evaluate)(s.slots)));
}
pub proof fn lemma_disjoint_after_pop(s:PendingState,term:PureTerm)
    requires reads_untouched_by_pending(term,s.pending),
    ensures reads_untouched_by_pending(term,after_pop(s).pending),
{
    let after=after_pop(s);
    assert forall |d:nat| #[trigger] term.reads.contains(d) implies !pending_destination(after.pending,d) by {
        assert forall |i:int| 0<=i<after.pending.len() implies #[trigger] after.pending[i].dst!=d by {
            assert(after.pending[i]==s.pending[i]);
        }
    }
}

pub open spec fn defer_unary(s:PendingState,op:spec_fn(u64)->u64)->PendingState {
    after_push(after_pop(s),unary_term(pop_term(s),op))
}
pub proof fn lemma_defer_unary(s:PendingState,op:spec_fn(u64)->u64)
    requires state_sound(s),s.locals<s.height,
    ensures state_sound(defer_unary(s,op)),
        observation(defer_unary(s,op))==observation(s).subrange(0,(s.height-1) as int).push(op(observation(s).last())),
{
    let p=after_pop(s);let t=pop_term(s);let u=unary_term(t,op);
    lemma_state_pop(s);lemma_unary_term_sound(t,op,s.slots.len());
    lemma_state_push(p,u);
}
pub open spec fn defer_binary(s:PendingState,op:spec_fn(u64,u64)->u64)->PendingState {
    let p=after_pop(s);let q=after_pop(p);
    after_push(q,binary_term(pop_term(p),pop_term(s),op))
}
pub proof fn lemma_defer_binary(s:PendingState,op:spec_fn(u64,u64)->u64)
    requires state_sound(s),s.locals+2<=s.height,
    ensures state_sound(defer_binary(s,op)),
        observation(defer_binary(s,op))==observation(s).subrange(0,(s.height-2) as int)
            .push(op(observation(s)[(s.height-2) as int],observation(s).last())),
{
    let p=after_pop(s);let q=after_pop(p);let l=pop_term(p);let r=pop_term(s);let result=binary_term(l,r,op);
    lemma_state_pop(s);lemma_state_pop(p);lemma_disjoint_after_pop(p,r);
    lemma_binary_term_sound(l,r,op,s.slots.len());
    assert forall |d:nat| #[trigger] result.reads.contains(d) implies !pending_destination(q.pending,d) by {
        assert(l.reads.contains(d)||r.reads.contains(d));
    }
    lemma_state_push(q,result);
    assert(observation(q) =~= observation(s).subrange(0,(s.height-2) as int));
}
pub open spec fn defer_select(s:PendingState)->PendingState {
    let p=after_pop(s);let q=after_pop(p);let r=after_pop(q);
    after_push(r,select_term(pop_term(q),pop_term(p),pop_term(s)))
}
pub proof fn lemma_defer_select(s:PendingState)
    requires state_sound(s),s.locals+3<=s.height,
    ensures state_sound(defer_select(s)),
        observation(defer_select(s))==observation(s).subrange(0,(s.height-3) as int).push(
            if observation(s).last() as u32!=0u32{observation(s)[(s.height-3) as int]}else{observation(s)[(s.height-2) as int]}),
{
    let p=after_pop(s);let q=after_pop(p);let r=after_pop(q);
    let then_term=pop_term(q);let else_term=pop_term(p);let cond=pop_term(s);
    let result=select_term(then_term,else_term,cond);
    lemma_state_pop(s);lemma_state_pop(p);lemma_state_pop(q);
    lemma_disjoint_after_pop(p,cond);lemma_disjoint_after_pop(q,cond);lemma_disjoint_after_pop(q,else_term);
    lemma_select_term_sound(then_term,else_term,cond,s.slots.len());
    assert forall |d:nat| #[trigger] result.reads.contains(d) implies !pending_destination(r.pending,d) by {
        assert(then_term.reads.contains(d)||else_term.reads.contains(d)||cond.reads.contains(d));
    }
    lemma_state_push(r,result);
    assert(observation(r) =~= observation(s).subrange(0,(s.height-3) as int));
}

// A materialization barrier changes only representation, not the observable
// stack prefix. Native formatting failures and actual Vec draining are not
// covered by this pure mathematical theorem.
pub proof fn lemma_materialize_state(s:PendingState)
    requires state_sound(s),
    ensures state_sound(materialize(s)),materialize(s).pending.len()==0,
        observation(materialize(s))==observation(s),
{
    lemma_flush_snapshot(s.pending,s.slots);
}
pub open spec fn defer_local_write(s:PendingState,local:nat,tee:bool)->PendingState {
    let before=after_pop(s);let flush=materialize(before);
    let written=PendingState{slots:flush.slots.update(local as int,(pop_term(s).evaluate)(flush.slots)),..flush};
    if tee{after_push(written,slot_term(local))}else{written}
}

pub proof fn lemma_defer_local_write(s:PendingState,local:nat,tee:bool)
    requires state_sound(s),s.locals<s.height,local<s.locals,
    ensures state_sound(defer_local_write(s,local,tee)),
        observation(defer_local_write(s,local,tee))==
            if tee{observation(s).subrange(0,(s.height-1) as int).update(local as int,observation(s).last()).push(observation(s).last())}
            else{observation(s).subrange(0,(s.height-1) as int).update(local as int,observation(s).last())},
{
    let before=after_pop(s);let t=pop_term(s);let flush=materialize(before);
    lemma_state_pop(s);lemma_materialize_state(before);
    lemma_flush_snapshot(before.pending,s.slots);
    assert forall |d:nat| #[trigger] t.reads.contains(d) implies d<s.slots.len()&&s.slots[d as int]==flush.slots[d as int] by {
        assert(!pending_destination(before.pending,d));
    }
    assert(same_reads(t.reads,s.slots,flush.slots));
    assert((t.evaluate)(flush.slots)==(t.evaluate)(s.slots));
    let written=PendingState{slots:flush.slots.update(local as int,(t.evaluate)(flush.slots)),..flush};
    assert(state_sound(written));
    assert(observation(written) =~= observation(s).subrange(0,(s.height-1) as int).update(local as int,observation(s).last()));
    if tee{
        let alias=slot_term(local);lemma_slot_term_sound(local,s.slots.len());
        lemma_state_push(written,alias);
    }
}

}
