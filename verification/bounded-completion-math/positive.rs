use vstd::prelude::*;
#[path="worklist.rs"] pub mod worklist;
use worklist::*;
use worklist::closure::*;
use worklist::closure::dag::*;
verus! {
pub proof fn lemma_empty_absorbs(ops:Seq<Def>,w:Work,k:nat)
    requires w.1.len()==0
    ensures run(ops,w,k)==w
    decreases k
{
    if k>0 {
        lemma_empty_absorbs(ops,w,(k-1) as nat);
        assert(step_work(ops,w)==w);
    }
}
pub proof fn lemma_active_pops(ops:Seq<Def>,w:Work,k:nat)
    ensures run(ops,w,k).1.len()>0 ==> run(ops,w,k).3==w.3+k
    decreases k
{
    if k>0 {
        let p=(k-1) as nat;
        let before=run(ops,w,p);let after=run(ops,w,k);
        assert(after==step_work(ops,before));
        if after.1.len()>0 {
            if before.1.len()==0 {assert(after==before);assert(false);}
            assert(before.1.len()>0);
            lemma_active_pops(ops,w,p);
            assert(before.3==w.3+p);
            assert(after.3==before.3+1);
        }
    }
}
pub proof fn lemma_bounded_completion(ops:Seq<Def>,roots:Set<int>,q:Seq<int>,inputs:nat)
    requires forall|j:int| roots.contains(j)== #[trigger] q.contains(j),
        forall|j:int| #[trigger] within(roots,j,ops.len()),
        forall|i:int| 0<=i<ops.len() ==> #[trigger] valid_def(ops[i],i,inputs)
    ensures {
        let bound=q.len()+2*ops.len();let w=run(ops,init(q),bound);
        w.1.len()==0 && w.0==close_down(ops,roots,ops.len()) && w.2<=ops.len() && w.3<=bound
    },
{
    let bound=q.len()+2*ops.len();
    lemma_closed_roots(ops,roots,inputs);
    let target=close_down(ops,roots,ops.len());
    lemma_init(ops,roots,target,q);lemma_run(ops,roots,target,q.len(),init(q),inputs,bound);
    let w=run(ops,init(q),bound);
    assert forall|j:int| #[trigger] within(w.0,j,ops.len()) by {
        if w.0.contains(j) {assert(range_ok(w,j,ops.len()));}
    }
    lemma_size_bound(w.0,ops.len());
    assert(w.2==w.0.len() && w.2<=ops.len());
    if w.1.len()>0 {
        lemma_active_pops(ops,init(q),bound);
        assert(w.3==bound);
        assert(w.3+w.1.len()<=q.len()+2*w.2);
        assert(false);
    }
    lemma_finished_least(ops,roots,q,inputs,bound);
}
pub open spec fn repeated_edges()->Seq<Def> {
    seq![(1nat,0int,0int,7u64),(3nat,0int,0int,0u64),(3nat,1int,1int,0u64)]
}
pub proof fn lemma_duplicate_chain()
    ensures run(repeated_edges(),init(seq![2int]),4).1==seq![1int],
        run(repeated_edges(),init(seq![2int]),5).1.len()==0,
        run(repeated_edges(),init(seq![2int]),5).2==3,
        run(repeated_edges(),init(seq![2int]),5).3==5
{
    reveal_with_fuel(run,6);
    let w0=init(seq![2int]);let w1=step_work(repeated_edges(),w0);
    let w2=step_work(repeated_edges(),w1);let w3=step_work(repeated_edges(),w2);
    let w4=step_work(repeated_edges(),w3);let w5=step_work(repeated_edges(),w4);
    assert(w1.1 =~= seq![1int,1int]);assert(w1.0 =~= set![2int]);
    assert(w2.1 =~= seq![1int,0int,0int]);assert(w2.0 =~= set![2int,1int]);
    assert(w3.1 =~= seq![1int,0int]);assert(w3.0 =~= set![2int,1int,0int]);
    assert(w4.1 =~= seq![1int]);assert(w5.1 =~= Seq::<int>::empty());
    assert(run(repeated_edges(),w0,4)==w4 && run(repeated_edges(),w0,5)==w5);
}
} // verus
