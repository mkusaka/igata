use vstd::prelude::*;
#[path="dag.rs"] pub mod dag;
use dag::*;
verus! {
pub open spec fn step(ops:Seq<Def>,s:Set<int>,i:int)->Set<int> {
    let o=ops[i];
    if !s.contains(i) || o.0<=1 { s }
    else if o.0==2 {s.insert(o.1)}
    else {s.insert(o.1).insert(o.2)}
}
pub open spec fn close_down(ops:Seq<Def>,s:Set<int>,k:nat)->Set<int>
    decreases k
{
    if k==0 {s}
    else { let i=(k-1) as nat;close_down(ops,step(ops,s,i as int),i) }
}
pub open spec fn same_member(a:Set<int>,b:Set<int>,j:int)->bool {
    a.contains(j)==b.contains(j)
}
pub open spec fn within(s:Set<int>,j:int,n:nat)->bool {
    s.contains(j) ==> 0<=j<n
}
pub proof fn lemma_step(ops:Seq<Def>,s:Set<int>,i:int,inputs:nat)
    requires 0<=i<ops.len(),valid_def(ops[i],i,inputs),
        forall|j:int| #[trigger] within(s,j,ops.len())
    ensures s.subset_of(step(ops,s,i)),
        forall|j:int| i<=j ==> #[trigger] same_member(step(ops,s,i),s,j),
        forall|j:int| #[trigger] within(step(ops,s,i),j,ops.len()),
        closed_at(ops,step(ops,s,i),i)
{
    let t=step(ops,s,i);let o=ops[i];
    assert forall|j:int| i<=j implies #[trigger] same_member(t,s,j) by {
        if o.0>=2 {assert(o.1<i);if o.0>=3 {assert(o.2<i);} }
    }
    assert forall|j:int| #[trigger] within(t,j,ops.len()) by {
        if t.contains(j) && !s.contains(j) {
            assert(o.0>=2);
            if j==o.1 {assert(0<=o.1<i);}
            else {assert(o.0>=3 && j==o.2 && 0<=o.2<i);}
        } else {assert(within(s,j,ops.len()));}
    }
    assert(same_member(t,s,i));
}
pub proof fn lemma_closure(ops:Seq<Def>,s:Set<int>,k:nat,inputs:nat)
    requires k<=ops.len(),
        forall|i:int| 0<=i<ops.len() ==> #[trigger] valid_def(ops[i],i,inputs),
        forall|j:int| #[trigger] within(s,j,ops.len())
    ensures s.subset_of(close_down(ops,s,k)),
        forall|j:int| k<=j ==> #[trigger] same_member(close_down(ops,s,k),s,j),
        forall|j:int| #[trigger] within(close_down(ops,s,k),j,ops.len()),
        forall|j:int| 0<=j<k ==> #[trigger] closed_at(ops,close_down(ops,s,k),j)
    decreases k
{
    if k>0 {
        let i=(k-1) as nat;let t=step(ops,s,i as int);
        assert(valid_def(ops[i as int],i as int,inputs));
        lemma_step(ops,s,i as int,inputs);lemma_closure(ops,t,i,inputs);
        let z=close_down(ops,s,k);
        assert(z==close_down(ops,t,i));
        assert(s.subset_of(t) && t.subset_of(z));
        assert forall|j:int| k<=j implies #[trigger] same_member(z,s,j) by {
            assert(same_member(z,t,j));assert(same_member(t,s,j));
        }
        assert forall|j:int| 0<=j<k implies #[trigger] closed_at(ops,z,j) by {
            if j<i {assert(closed_at(ops,z,j));}
            else {
                assert(j==i as int);assert(same_member(z,t,j));assert(closed_at(ops,t,j));
                let o=ops[j];
                if z.contains(j) && o.0>=2 {
                    assert(t.contains(j) && t.contains(o.1));assert(z.contains(o.1));
                    if o.0>=3 {assert(t.contains(o.2));assert(z.contains(o.2));}
                }
            }
        }
    }
}
pub proof fn lemma_least(ops:Seq<Def>,s:Set<int>,t:Set<int>,k:nat)
    requires k<=ops.len(),s.subset_of(t),
        forall|j:int| 0<=j<k ==> #[trigger] closed_at(ops,t,j)
    ensures close_down(ops,s,k).subset_of(t)
    decreases k
{
    if k>0 {
        let i=(k-1) as nat;let next=step(ops,s,i as int);let o=ops[i as int];
        assert(closed_at(ops,t,i as int));
        assert forall|j:int| #[trigger] next.contains(j) implies t.contains(j) by {
            if !s.contains(j) {
                assert(s.contains(i as int) && t.contains(i as int) && o.0>=2);
                if j==o.1 {assert(t.contains(o.1));}
                else {assert(o.0>=3 && j==o.2 && t.contains(o.2));}
            }
        }
        lemma_least(ops,next,t,i);
    }
}
pub proof fn lemma_closed_roots(ops:Seq<Def>,roots:Set<int>,inputs:nat)
    requires forall|i:int| 0<=i<ops.len() ==> #[trigger] valid_def(ops[i],i,inputs),
        forall|j:int| #[trigger] within(roots,j,ops.len())
    ensures roots.subset_of(close_down(ops,roots,ops.len())),
        forall|j:int| #[trigger] within(close_down(ops,roots,ops.len()),j,ops.len()),
        forall|j:int| 0<=j<ops.len() ==> #[trigger] closed_at(ops,close_down(ops,roots,ops.len()),j)
{
    lemma_closure(ops,roots,ops.len(),inputs);
}
pub proof fn lemma_minimal_closed_roots(ops:Seq<Def>,roots:Set<int>,target:Set<int>)
    requires roots.subset_of(target),
        forall|j:int| 0<=j<ops.len() ==> #[trigger] closed_at(ops,target,j)
    ensures close_down(ops,roots,ops.len()).subset_of(target)
{
    lemma_least(ops,roots,target,ops.len());
}
pub open spec fn chain()->Seq<Def> {
    seq![(1nat,0int,0int,7u64),(2nat,0int,0int,0u64),(2nat,1int,0int,0u64),(1nat,0int,0int,99u64)]
}
pub proof fn lemma_concrete_chain()
    ensures close_down(chain(),set![2int],4)==set![0int,1int,2int]
{
    reveal_with_fuel(close_down,5);
    assert(close_down(chain(),set![2int],4) =~= set![0int,1int,2int]);
}
} // verus
