use vstd::prelude::*;
verus! {
pub type Walk=(Seq<int>,Option<int>); // canonical signature trace, unapplied node if exhausted
pub open spec fn node_ok(par:Seq<Option<int>>,node:Option<int>)->bool {
    match node { None=>true, Some(i)=>0<=i<par.len() }
}
pub open spec fn edge_ok(par:Seq<Option<int>>,canon:Seq<int>,rank:Seq<nat>,sigcount:nat,i:int)->bool {
    0<=canon[i]<sigcount && rank[i]<par.len() &&
    match par[i] {
        None=>true,
        Some(j)=>0<=j<par.len() && rank[j]<rank[i],
    }
}
pub open spec fn shape(par:Seq<Option<int>>,canon:Seq<int>,rank:Seq<nat>,sigcount:nat)->bool {
    par.len()==canon.len() && par.len()==rank.len() &&
    forall|i:int| 0<=i<par.len() ==> #[trigger] edge_ok(par,canon,rank,sigcount,i)
}
pub open spec fn enough(rank:Seq<nat>,node:Option<int>,budget:nat)->bool {
    match node { None=>true, Some(i)=>rank[i]<budget }
}
pub open spec fn walk(par:Seq<Option<int>>,canon:Seq<int>,node:Option<int>,budget:nat)->Walk
    decreases budget
{
    if budget==0 || node.is_none() { (Seq::empty(),node) }
    else {
        let i=node.unwrap();
        let r=walk(par,canon,par[i],(budget-1) as nat);
        (seq![canon[i]]+r.0,r.1)
    }
}
pub open spec fn walk_acc(par:Seq<Option<int>>,canon:Seq<int>,node:Option<int>,budget:nat,acc:Seq<int>)->Walk
    decreases budget
{
    if budget==0 || node.is_none() { (acc,node) }
    else {
        let i=node.unwrap();
        walk_acc(par,canon,par[i],(budget-1) as nat,acc.push(canon[i]))
    }
}
pub proof fn lemma_acc_same(par:Seq<Option<int>>,canon:Seq<int>,rank:Seq<nat>,sigcount:nat,node:Option<int>,budget:nat,acc:Seq<int>)
    requires shape(par,canon,rank,sigcount),node_ok(par,node)
    ensures walk_acc(par,canon,node,budget,acc).0==acc+walk(par,canon,node,budget).0,
            walk_acc(par,canon,node,budget,acc).1==walk(par,canon,node,budget).1
    decreases budget
{
    if budget==0 || node.is_none() {
        assert(acc+Seq::<int>::empty() =~= acc);
    } else {
        let i=node.unwrap();
        let next=par[i];
        assert(edge_ok(par,canon,rank,sigcount,i));
        assert(node_ok(par,next));
        lemma_acc_same(par,canon,rank,sigcount,next,(budget-1) as nat,acc.push(canon[i]));
        let rest=walk(par,canon,next,(budget-1) as nat).0;
        assert(acc.push(canon[i])+rest =~= acc+(seq![canon[i]]+rest));
    }
}
pub proof fn lemma_rank_complete(par:Seq<Option<int>>,canon:Seq<int>,rank:Seq<nat>,sigcount:nat,node:Option<int>,a:nat,b:nat)
    requires shape(par,canon,rank,sigcount),node_ok(par,node),enough(rank,node,a),enough(rank,node,b)
    ensures walk(par,canon,node,a).1.is_none(),
            walk(par,canon,node,b).1.is_none(),
            walk(par,canon,node,a).0==walk(par,canon,node,b).0
    decreases a
{
    if node.is_some() {
        let i=node.unwrap();
        assert(a>0 && b>0);
        assert(edge_ok(par,canon,rank,sigcount,i));
        let next=par[i];
        assert(node_ok(par,next));
        if next.is_some() {
            assert(rank[next.unwrap()]<rank[i]);
            assert(rank[next.unwrap()]<(a-1) as nat);
            assert(rank[next.unwrap()]<(b-1) as nat);
        }
        lemma_rank_complete(par,canon,rank,sigcount,next,(a-1) as nat,(b-1) as nat);
    }
}
pub proof fn lemma_table_budget(par:Seq<Option<int>>,canon:Seq<int>,rank:Seq<nat>,sigcount:nat,node:Option<int>,b:nat)
    requires shape(par,canon,rank,sigcount),node_ok(par,node),b>=par.len()
    ensures walk(par,canon,node,par.len()).1.is_none(),
            walk_acc(par,canon,node,b,Seq::<int>::empty()).1.is_none(),
            walk_acc(par,canon,node,b,Seq::<int>::empty()).0==walk(par,canon,node,par.len()).0
{
    if node.is_some() {
        assert(edge_ok(par,canon,rank,sigcount,node.unwrap()));
    }
    lemma_rank_complete(par,canon,rank,sigcount,node,par.len(),b);
    lemma_acc_same(par,canon,rank,sigcount,node,b,Seq::empty());
    assert(Seq::<int>::empty()+walk(par,canon,node,b).0 =~= walk(par,canon,node,b).0);
}
pub open spec fn event_trace(sigs:Seq<int>,id:int)->Seq<(int,int)> {
    Seq::new(sigs.len(),|i:int| (sigs[i],id))
}
pub proof fn lemma_event_order(sigs:Seq<int>,id:int)
    ensures event_trace(sigs,id).len()==sigs.len(),
            forall|i:int| 0<=i<sigs.len() ==> #[trigger] event_trace(sigs,id)[i] == (sigs[i],id)
{
}
pub proof fn lemma_canonical_trace_equal(par:Seq<Option<int>>,canon:Seq<int>,rank:Seq<nat>,sigcount:nat,node:Option<int>,b:nat,id:int)
    requires shape(par,canon,rank,sigcount),node_ok(par,node),b>=par.len()
    ensures event_trace(walk_acc(par,canon,node,b,Seq::<int>::empty()).0,id)
            ==event_trace(walk(par,canon,node,par.len()).0,id)
{
    lemma_table_budget(par,canon,rank,sigcount,node,b);
}
pub open spec fn wp()->Seq<Option<int>> { seq![None::<int>,Some(0int),Some(1int)] }
pub open spec fn wc()->Seq<int> { seq![0int,0int,2int] }
pub open spec fn wr()->Seq<nat> { seq![0nat,1nat,2nat] }
pub proof fn lemma_nonvacuous_duplicate()
    ensures shape(wp(),wc(),wr(),3),
            walk(wp(),wc(),Some(2int),3)==(seq![2int,0int,0int],None::<int>),
            walk_acc(wp(),wc(),Some(2int),4,Seq::<int>::empty())==(seq![2int,0int,0int],None::<int>),
            event_trace(walk(wp(),wc(),Some(2int),3).0,9)==seq![(2int,9int),(0int,9int),(0int,9int)]
{
    let p=wp();let c=wc();let r=wr();
    assert forall|i:int| 0<=i<p.len() implies #[trigger] edge_ok(p,c,r,3,i) by {
        if i==0 { assert(p[i]==None::<int>); }
        else if i==1 { assert(p[i]==Some(0int)); }
        else { assert(i==2);assert(p[i]==Some(1int)); }
    }
    assert(shape(p,c,r,3));
    reveal_with_fuel(walk,4);
    assert(walk(p,c,Some(2int),3).0 =~= seq![2int,0int,0int]);
    assert(walk(p,c,Some(2int),3).1.is_none());
    lemma_table_budget(p,c,r,3,Some(2int),4);
    lemma_event_order(walk(p,c,Some(2int),3).0,9);
    assert(event_trace(walk(p,c,Some(2int),3).0,9) =~= seq![(2int,9int),(0int,9int),(0int,9int)]);
}
pub proof fn lemma_self_cycle_invalid(p:Seq<Option<int>>,c:Seq<int>,rank:Seq<nat>,sigcount:nat,i:int)
    requires 0<=i<p.len(),p[i]==Some(i)
    ensures !shape(p,c,rank,sigcount)
{
    if shape(p,c,rank,sigcount) { assert(edge_ok(p,c,rank,sigcount,i)); }
}
} // verus
