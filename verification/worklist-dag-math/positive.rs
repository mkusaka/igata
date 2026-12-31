use vstd::prelude::*;
#[path="closure.rs"] pub mod closure;
use closure::*;
use closure::dag::*;
verus! {
pub type Work=(Set<int>,Seq<int>,nat,nat); // expanded, pending, fresh expansions, actual pops
pub open spec fn union_has(w:Work,j:int)->bool { w.0.contains(j)||w.1.contains(j) }
pub open spec fn range_ok(w:Work,j:int,n:nat)->bool { union_has(w,j) ==> 0<=j<n }
pub open spec fn roots_kept(w:Work,roots:Set<int>,j:int)->bool { roots.contains(j) ==> union_has(w,j) }
pub open spec fn inside(w:Work,target:Set<int>,j:int)->bool { union_has(w,j) ==> target.contains(j) }
pub open spec fn expanded_closed(ops:Seq<Def>,w:Work,i:int)->bool {
    let o=ops[i];
    !w.0.contains(i) || (o.0<=1 || (union_has(w,o.1) && (o.0==2 || union_has(w,o.2))))
}
pub open spec fn init(roots:Seq<int>)->Work {(Set::empty(),roots,0nat,0nat)}
pub open spec fn expanded_pending(p:Seq<int>,o:Def)->Seq<int> {
    if o.0<=1 {p} else if o.0==2 {p.push(o.1)} else {p.push(o.1).push(o.2)}
}
pub open spec fn step_work(ops:Seq<Def>,w:Work)->Work {
    if w.1.len()==0 {w}
    else {
        let v=w.1.last();let p=w.1.drop_last();let o=ops[v];
        if w.0.contains(v) {(w.0,p,w.2,w.3+1)}
        else {
            let q=expanded_pending(p,o);
            (w.0.insert(v),q,w.2+1,w.3+1)
        }
    }
}
pub open spec fn work_ok(ops:Seq<Def>,roots:Set<int>,target:Set<int>,initial:nat,w:Work)->bool {
    w.2==w.0.len() && w.3+w.1.len()<=initial+2*w.2 &&
    (forall|j:int| #[trigger] range_ok(w,j,ops.len())) &&
    (forall|j:int| #[trigger] roots_kept(w,roots,j)) &&
    (forall|j:int| #[trigger] inside(w,target,j)) &&
    (forall|i:int| 0<=i<ops.len() ==> #[trigger] expanded_closed(ops,w,i))
}
pub proof fn lemma_pop_members(p:Seq<int>,v:int,j:int)
    requires p.len()>0,v==p.last()
    ensures p.contains(j)==(p.drop_last().contains(j)||j==v)
{
    assert(p.drop_last().push(v) =~= p);
}
pub proof fn lemma_push_member(p:Seq<int>,x:int,j:int)
    ensures p.push(x).contains(j)==(p.contains(j)||j==x)
{
    let q=p.push(x);
    if p.contains(j) {
        let k=choose|k:int| 0<=k<p.len() && p[k]==j;
        assert(q[k]==j);
        assert(q.contains(j));
    }
    if j==x {
        assert(q[p.len() as int]==j);
        assert(q.contains(j));
    }
    if q.contains(j) {
        let k=choose|k:int| 0<=k<q.len() && q[k]==j;
        if k<p.len() {assert(p[k]==j);assert(p.contains(j));}
        else {assert(k==p.len() as int && j==x);}
    }
}
pub proof fn lemma_expand_member(p:Seq<int>,o:Def,j:int)
    ensures expanded_pending(p,o).contains(j)==(p.contains(j)||(o.0>=2 && j==o.1)||(o.0>=3 && j==o.2))
{
    if o.0>=2 {lemma_push_member(p,o.1,j);if o.0>=3 {lemma_push_member(p.push(o.1),o.2,j);} }
}
pub proof fn lemma_step(ops:Seq<Def>,roots:Set<int>,target:Set<int>,initial:nat,w:Work,inputs:nat)
    requires work_ok(ops,roots,target,initial,w),
        forall|i:int| 0<=i<ops.len() ==> #[trigger] valid_def(ops[i],i,inputs),
        forall|i:int| 0<=i<ops.len() ==> #[trigger] closed_at(ops,target,i)
    ensures work_ok(ops,roots,target,initial,step_work(ops,w)),
        step_work(ops,w).3==w.3+if w.1.len()>0 {1nat} else {0nat}
{
    if w.1.len()>0 {
        let v=w.1.last();let p=w.1.drop_last();let q=step_work(ops,w);
        lemma_pop_members(w.1,v,v);assert(w.1.contains(v));assert(range_ok(w,v,ops.len()));assert(0<=v<ops.len());assert(inside(w,target,v));let o=ops[v];
        assert(valid_def(o,v,inputs));assert(closed_at(ops,target,v));
        assert(p.len()+1==w.1.len());
        if w.0.contains(v) { assert(q.0==w.0 && q.2==w.2 && q.1==p); }
        else {assert(q.0==w.0.insert(v) && q.0.len()==w.0.len()+1 && q.2==w.2+1);}
        assert(q.1.len()<=p.len()+if w.0.contains(v) {0nat} else {2nat});
        assert forall|j:int| union_has(w,j) implies #[trigger] union_has(q,j) by {
            lemma_pop_members(w.1,v,j);
            if j==v {assert(q.0.contains(v));}
            else if w.1.contains(j) {assert(p.contains(j));if !w.0.contains(v) {lemma_expand_member(p,o,j);} assert(q.1.contains(j));}
            else {assert(w.0.contains(j));}
        }
        assert forall|j:int| #[trigger] range_ok(q,j,ops.len()) by {
            if union_has(q,j) {
                lemma_pop_members(w.1,v,j);
                if union_has(w,j) {assert(range_ok(w,j,ops.len()));}
                else {
                    assert(!w.0.contains(v) && o.0>=2);
                    if j==o.1 {assert(0<=o.1<v);}
                    else {assert(o.0>=3 && j==o.2 && 0<=o.2<v);}
                }
            }
        }
        assert forall|j:int| #[trigger] roots_kept(q,roots,j) by {
            if roots.contains(j) {assert(roots_kept(w,roots,j));assert(union_has(q,j));}
        }
        assert forall|j:int| #[trigger] inside(q,target,j) by {
            if union_has(q,j) {
                lemma_pop_members(w.1,v,j);
                if union_has(w,j) {assert(inside(w,target,j));}
                else {
                    assert(target.contains(v) && !w.0.contains(v) && o.0>=2);
                    if j==o.1 {assert(target.contains(o.1));}
                    else {assert(o.0>=3 && j==o.2 && target.contains(o.2));}
                }
            }
        }
        assert forall|i:int| 0<=i<ops.len() implies #[trigger] expanded_closed(ops,q,i) by {
            let x=ops[i];
            if q.0.contains(i) && x.0>=2 {
                if w.0.contains(i) {
                    assert(expanded_closed(ops,w,i));
                    assert(union_has(q,x.1));if x.0>=3 {assert(union_has(q,x.2));}
                } else {
                    assert(i==v && !w.0.contains(v));lemma_expand_member(p,o,o.1);assert(q.1.contains(o.1));
                    if o.0>=3 {lemma_expand_member(p,o,o.2);assert(q.1.contains(o.2));}
                }
            }
        }
    }
}
pub proof fn lemma_init(ops:Seq<Def>,roots:Set<int>,target:Set<int>,q:Seq<int>)
    requires forall|j:int| roots.contains(j)== #[trigger] q.contains(j),
        forall|j:int| #[trigger] within(roots,j,ops.len()),
        roots.subset_of(target)
    ensures work_ok(ops,roots,target,q.len(),init(q))
{
    let w=init(q);
    assert forall|j:int| #[trigger] range_ok(w,j,ops.len()) by {
        if union_has(w,j) {assert(roots.contains(j));assert(within(roots,j,ops.len()));}
    }
    assert forall|j:int| #[trigger] roots_kept(w,roots,j) by {
        if roots.contains(j) {assert(q.contains(j));}
    }
    assert forall|j:int| #[trigger] inside(w,target,j) by {
        if union_has(w,j) {assert(roots.contains(j));}
    }
}
pub open spec fn run(ops:Seq<Def>,w:Work,k:nat)->Work
    decreases k
{
    if k==0 {w} else { step_work(ops,run(ops,w,(k-1) as nat)) }
}
pub proof fn lemma_run(ops:Seq<Def>,roots:Set<int>,target:Set<int>,initial:nat,w:Work,inputs:nat,k:nat)
    requires work_ok(ops,roots,target,initial,w),
        forall|i:int| 0<=i<ops.len() ==> #[trigger] valid_def(ops[i],i,inputs),
        forall|i:int| 0<=i<ops.len() ==> #[trigger] closed_at(ops,target,i)
    ensures work_ok(ops,roots,target,initial,run(ops,w,k))
    decreases k
{
    if k>0 {
        lemma_run(ops,roots,target,initial,w,inputs,(k-1) as nat);
        lemma_step(ops,roots,target,initial,run(ops,w,(k-1) as nat),inputs);
    }
}
pub proof fn lemma_size_bound(s:Set<int>,n:nat)
    requires forall|j:int| #[trigger] within(s,j,n)
    ensures s.len()<=n
    decreases n
{
    if n==0 {
        assert forall|j:int| #[trigger] s.contains(j) implies false by {assert(within(s,j,0));}
        assert(s =~= Set::<int>::empty());
    } else {
        let i=(n-1) as int;let t=s.remove(i);
        assert forall|j:int| #[trigger] within(t,j,(n-1) as nat) by {
            if t.contains(j) {
                assert(s.contains(j) && j!=i);assert(within(s,j,n));
            }
        }
        lemma_size_bound(t,(n-1) as nat);
        if s.contains(i) {assert(s.len()==t.len()+1);} else {assert(s =~= t);}
    }
}
pub proof fn lemma_finished_least(ops:Seq<Def>,roots:Set<int>,q:Seq<int>,inputs:nat,k:nat)
    requires forall|j:int| roots.contains(j)== #[trigger] q.contains(j),
        forall|j:int| #[trigger] within(roots,j,ops.len()),
        forall|i:int| 0<=i<ops.len() ==> #[trigger] valid_def(ops[i],i,inputs),
        run(ops,init(q),k).1.len()==0
    ensures run(ops,init(q),k).0==close_down(ops,roots,ops.len()),
        run(ops,init(q),k).2<=ops.len(),
        run(ops,init(q),k).3<=q.len()+2*ops.len()
{
    lemma_closed_roots(ops,roots,inputs);
    let target=close_down(ops,roots,ops.len());
    lemma_init(ops,roots,target,q);lemma_run(ops,roots,target,q.len(),init(q),inputs,k);
    let w=run(ops,init(q),k);
    assert forall|j:int| #[trigger] within(w.0,j,ops.len()) by {
        if w.0.contains(j) {assert(range_ok(w,j,ops.len()));}
    }
    lemma_size_bound(w.0,ops.len());
    assert forall|j:int| roots.contains(j) implies #[trigger] w.0.contains(j) by {
        assert(roots_kept(w,roots,j));assert(!w.1.contains(j));
    }
    assert forall|i:int| 0<=i<ops.len() implies #[trigger] closed_at(ops,w.0,i) by {
        assert(expanded_closed(ops,w,i));
        if w.0.contains(i) && ops[i].0>=2 {
            assert(!w.1.contains(ops[i].1));
            if ops[i].0>=3 {assert(!w.1.contains(ops[i].2));}
        }
    }
    lemma_minimal_closed_roots(ops,roots,w.0);
    assert forall|j:int| w.0.contains(j) implies #[trigger] target.contains(j) by {
        assert(inside(w,target,j));
    }
    assert(w.0 =~= target);
}
pub proof fn lemma_duplicate_pop_witness()
    ensures step_work(chain(),(set![0int],seq![0int],1nat,1nat))==(set![0int],Seq::<int>::empty(),1nat,2nat)
{
    assert(seq![0int].drop_last() =~= Seq::<int>::empty());
}
} // verus
