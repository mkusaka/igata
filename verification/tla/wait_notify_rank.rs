//! Conditional liveness of one resolved-address waiter. Reuses the existing
//! transition relation; existential CPU steps are not observed native calls.
use vstd::prelude::*;
use crate::defs::*;
use crate::rules::*;
use crate::wait_protocol::*;

verus! {
pub open spec fn goal(s: WaitState) -> bool { ready(s) || returned(s) }
pub open spec fn useful(s: WaitState, t: WaitState) -> bool {
    queued(s) && exists |c: u64| (c as u32) > 0 && #[trigger] wait_step(s, WaitAction::Notify(c)) == Some(t)
}
pub open spec fn rank_spec() -> TempPred<WaitState> {
    fair_wait_spec().and(generalized_weak_fairness(|s: WaitState| queued(s),
        |s: WaitState,t: WaitState| useful(s,t)))
}
pub open spec fn active(n: nat) -> TempPred<WaitState> {
    lift_state(|s: WaitState| queued(s) && s.ahead+1 <= n)
}
pub open spec fn done() -> TempPred<WaitState> { lift_state(|s: WaitState| goal(s)) }
pub open spec fn bound(n: nat) -> TempPred<WaitState> { done().or(active(n)) }

pub proof fn queue_step(s: WaitState,t: WaitState)
    requires wait_inv(s), queued(s), wait_next(s,t),
    ensures goal(t) || (queued(t) && t.ahead <= s.ahead),
{
    let a=choose |a: WaitAction| wait_step(s,a)==Some(t);
    lemma_wait_step(s,a);
    match a {
        WaitAction::Notify(c) => { lemma_notify_rank(s,c); },
        WaitAction::Poll(o,x) => { lemma_poll_priority_and_cleanup(s,o,x); },
        _ => {},
    }
}

pub proof fn service_step(s: WaitState,t: WaitState)
    requires wait_inv(s), useful(s,t),
    ensures goal(t) || (queued(t) && t.ahead < s.ahead),
{
    let c=choose |c: u64| (c as u32)>0 && #[trigger] wait_step(s,WaitAction::Notify(c))==Some(t);
    lemma_notify_rank(s,c);
    assert(s.queue_len>0);
    assert(notify_count(s.queue_len,c)>0);
}

pub proof fn rank_one(n:nat)
    requires n>0,
    ensures rank_spec().entails(bound(n).leads_to(bound((n-1) as nat))),
{
    let spec=rank_spec();
    let next=lift_action(|s: WaitState,t: WaitState| wait_next(s,t));
    let f=lift_action(|s: WaitState,t: WaitState| useful(s,t));
    let q=lift_state(|s: WaitState| queued(s));
    let p=active(n);
    let b=bound((n-1) as nat);
    let inv=lift_state(|s: WaitState| wait_inv(s));
    let keep=p.and(next).implies(later(p).or(later(b)));
    let adv=p.and(next).and(f).implies(later(b));
    wait_temporal_safety();
    assert(spec.entails(always(next)));
    assert forall |ex:Execution<WaitState>| #[trigger] spec.implies(wait_spec()).satisfied_by(ex) by {
        if spec.satisfied_by(ex) { assert(fair_wait_spec().satisfied_by(ex)); }
    }
    entails_trans(spec,wait_spec(),always(inv));
    assert(spec.entails(always(q).leads_to(f)));
    assert(p.entails(q));
    entails_preserved_by_always(p,q);
    assert forall |ex: Execution<WaitState>| #[trigger] spec.satisfied_by(ex)
        implies always(always(p).implies(always(q))).satisfied_by(ex) by {
        assert forall |i:nat| #[trigger] always(p).implies(always(q)).satisfied_by(ex.suffix(i)) by {}
    }
    leads_to_weaken(spec,always(q),f,always(p),f);
    assert forall |ex: Execution<WaitState>| #[trigger] spec.satisfied_by(ex)
        implies always(keep).satisfied_by(ex) by {
        assert(spec.implies(always(inv)).satisfied_by(ex));
        assert(always(inv).satisfied_by(ex));
        assert forall |i:nat| #[trigger] keep.satisfied_by(ex.suffix(i)) by {
            let e=ex.suffix(i);
            assert(inv.satisfied_by(e));
            if p.satisfied_by(e) && next.satisfied_by(e) {
                queue_step(e.head(),e.head_next());
                assert(e.suffix(1).head()==e.head_next());
            }
        }
    }
    assert forall |ex: Execution<WaitState>| #[trigger] spec.satisfied_by(ex)
        implies always(adv).satisfied_by(ex) by {
        assert(spec.implies(always(inv)).satisfied_by(ex));
        assert(always(inv).satisfied_by(ex));
        assert forall |i:nat| #[trigger] adv.satisfied_by(ex.suffix(i)) by {
            let e=ex.suffix(i);
            assert(inv.satisfied_by(e));
            if f.satisfied_by(e) && p.satisfied_by(e) {
                service_step(e.head(),e.head_next());
                assert(e.suffix(1).head()==e.head_next());
            }
        }
    }
    wf1_variant(spec,next,f,p,b);
    always_implies_to_leads_to(spec,done(),b);
    or_leads_to(spec,done(),p,b);
}

pub proof fn queued_finishes()
    ensures rank_spec().entails(lift_state(|s: WaitState| queued(s)).leads_to(lift_state(|s: WaitState| returned(s)))),
{
    let spec=rank_spec();
    let bp=|n:nat| bound(n);
    assert forall |n:nat| #![trigger bp(n)] n>0 implies spec.entails(bp(n).leads_to(bp((n-1) as nat))) by { rank_one(n); }
    leads_to_rank_step_one(spec,bp);
    let q=lift_state(|s:WaitState| queued(s));
    let r=lift_state(|s:WaitState| returned(s));
    let y=lift_state(|s:WaitState| ready(s));
    assert forall |ex:Execution<WaitState>| #[trigger] spec.satisfied_by(ex) implies q.leads_to(bp(0)).satisfied_by(ex) by {
        assert forall |i:nat| #[trigger] q.satisfied_by(ex.suffix(i)) implies eventually(bp(0)).satisfied_by(ex.suffix(i)) by {
            let e=ex.suffix(i);
            let n=e.head().ahead+1;
            assert(spec.entails(bp(n).leads_to(bp(0))));
            assert(spec.implies(bp(n).leads_to(bp(0))).satisfied_by(ex));
            assert(bp(n).leads_to(bp(0)).satisfied_by(ex));
            assert(bp(n).implies(eventually(bp(0))).satisfied_by(e));
            assert(bp(n).satisfied_by(e));
        }
    }
    ready_wait_liveness();
    assert forall |ex:Execution<WaitState>| #[trigger] spec.implies(fair_wait_spec()).satisfied_by(ex) by {}
    entails_trans(spec,fair_wait_spec(),y.leads_to(r));
    leads_to_self(r);
    or_leads_to(spec,y,r,r);
    leads_to_weaken(spec,y.or(r),r,bp(0),r);
    leads_to_trans(spec,q,bp(0),r);
}

pub open spec fn stalled_queue()->Execution<WaitState> {
    Execution { nat_to_state: |i:nat| if i==0 { initial_wait(2) } else { example_registered() } }
}

pub proof fn stalled_queue_witness()
    ensures fair_wait_spec().satisfied_by(stalled_queue()),
        queued(stalled_queue().suffix(1).head()),
        !eventually(done()).satisfied_by(stalled_queue().suffix(1)),
{
    let ex=stalled_queue();
    let next=lift_action(|s:WaitState,t:WaitState| wait_next(s,t));
    assert(wait_init(ex.head()));
    assert forall |i:nat| #[trigger] next.satisfied_by(ex.suffix(i)) by {
        let e=ex.suffix(i);
        if i==0 { assert(wait_step(e.head(),WaitAction::Enter(clear_tick(),true,u64::MAX))==Some(e.head_next())); }
        else { assert(wait_step(e.head(),WaitAction::Stutter)==Some(e.head_next())); }
    }
    let p=lift_state(|s:WaitState| ready(s));
    let f=lift_action(|s:WaitState,t:WaitState| poll_action(s,t));
    assert forall |i:nat| #[trigger] always(p).implies(eventually(f)).satisfied_by(ex.suffix(i)) by {
        assert(!p.satisfied_by(ex.suffix(i).suffix(0)));
    }
    assert forall |i:nat| !done().satisfied_by(#[trigger] ex.suffix(1).suffix(i)) by {}
}
pub proof fn useful_prefix_witness()
    ensures queued(after_notify(example_registered(),2)),
        after_notify(example_registered(),2).ahead==0,
        ready(after_notify(after_notify(example_registered(),2),1)),
        useful(example_registered(),after_notify(example_registered(),2)),
        useful(after_notify(example_registered(),2),after_notify(after_notify(example_registered(),2),1)),
{
    let s=example_registered();
    let t=after_notify(s,2);
    let u=after_notify(t,1);
    assert(wait_inv(s) && s.ahead==2 && s.queue_len==3);
    assert(wait_step(s,WaitAction::Notify(2))==Some(t));
    lemma_notify_rank(s,2);
    lemma_wait_step(s,WaitAction::Notify(2));
    assert(wait_step(t,WaitAction::Notify(1))==Some(u));
    lemma_notify_rank(t,1);
}

}
