use vstd::prelude::*;
verus! {
pub type Outcome=(bool,int); // success + exact token, or failure + exact diagnostic token
pub type Arrival=(int,Outcome); // ordinal + outcome
pub type Collector=(Seq<Option<Outcome>>,nat,Seq<int>,bool); // slots, next ordinal, private staged tokens, sealed
pub type Final=(nat,Seq<int>,Option<(int,int)>); // 0 pending, 1 committed, 2 validation failure; externally visible tokens

pub open spec fn ready(s:Seq<Option<Outcome>>,i:int)->bool {
    0<=i<s.len() && s[i].is_some() && s[i].unwrap().0
}
pub open spec fn filled(s:Seq<Option<Outcome>>,i:int)->bool {
    0<=i<s.len() && s[i].is_some()
}
pub open spec fn vacant(s:Seq<Option<Outcome>>,i:int)->bool {
    0<=i<s.len() && s[i].is_none()
}
pub open spec fn all_complete(s:Seq<Option<Outcome>>)->bool {
    forall|i:int| 0<=i<s.len() ==> #[trigger] filled(s,i)
}
pub open spec fn prefix_item(c:Collector,i:int)->bool {
    ready(c.0,i) && c.2[i]==c.0[i].unwrap().1
}
pub open spec fn state_ok(c:Collector,n:nat)->bool {
    c.0.len()==n && c.1<=n && c.2.len()==c.1 &&
    (forall|i:int| 0<=i<c.1 ==> #[trigger] prefix_item(c,i))
}
pub open spec fn blocked(c:Collector)->bool { c.1==c.0.len() || !ready(c.0,c.1 as int) }
pub open spec fn initial(n:nat)->Collector {
    (Seq::new(n,|i:int| None),0,Seq::empty(),false)
}
pub proof fn lemma_initial(n:nat)
    ensures state_ok(initial(n),n),blocked(initial(n)),!initial(n).3,
        forall|i:int| 0<=i<n ==> #[trigger] vacant(initial(n).0,i)
{
    assert forall|i:int| 0<=i<n implies #[trigger] vacant(initial(n).0,i) by {
        assert(initial(n).0[i] == None::<Outcome>);
    }
}
pub open spec fn advance(c:Collector)->Collector {
    (c.0,c.1+1,c.2.push(c.0[c.1 as int].unwrap().1),c.3)
}
pub proof fn lemma_advance(c:Collector,n:nat)
    requires state_ok(c,n),ready(c.0,c.1 as int)
    ensures state_ok(advance(c),n),advance(c).0==c.0,advance(c).1==c.1+1,advance(c).3==c.3
{
    let next=advance(c);
    assert forall|i:int| 0<=i<next.1 implies #[trigger] prefix_item(next,i) by {
        if i!=c.1 as int { assert(prefix_item(c,i));assert(next.2[i]==c.2[i]); }
    }
}
pub open spec fn drain(c:Collector,budget:nat)->Collector
    decreases budget
{
    if budget==0 || !ready(c.0,c.1 as int) { c }
    else { drain(advance(c),(budget-1) as nat) }
}
pub proof fn lemma_drain(c:Collector,n:nat,budget:nat)
    requires state_ok(c,n)
    ensures state_ok(drain(c,budget),n),drain(c,budget).0==c.0,drain(c,budget).3==c.3,
        c.1<=drain(c,budget).1,
        budget>=n-c.1 ==> blocked(drain(c,budget))
    decreases budget
{
    if budget>0 && ready(c.0,c.1 as int) {
        lemma_advance(c,n);lemma_drain(advance(c),n,(budget-1) as nat);
    }
}
pub open spec fn allowed(c:Collector,a:Arrival)->bool {
    !c.3 && 0<=a.0<c.0.len() && c.0[a.0].is_none()
}
pub open spec fn insert(c:Collector,a:Arrival)->Collector {
    (c.0.update(a.0,Some(a.1)),c.1,c.2,c.3)
}
pub open spec fn receive(c:Collector,a:Arrival)->Collector {
    drain(insert(c,a),c.0.len())
}
pub proof fn lemma_receive(c:Collector,n:nat,a:Arrival)
    requires state_ok(c,n),allowed(c,a)
    ensures state_ok(receive(c,a),n),blocked(receive(c,a)),!receive(c,a).3,
        receive(c,a).0==c.0.update(a.0,Some(a.1)),c.1<=receive(c,a).1
{
    if a.0<c.1 { assert(prefix_item(c,a.0)); }
    assert(c.1<=a.0);
    let mid=insert(c,a);
    assert forall|i:int| 0<=i<mid.1 implies #[trigger] prefix_item(mid,i) by {
        assert(prefix_item(c,i));assert(mid.0[i]==c.0[i]);
    }
    lemma_drain(mid,n,n);
}
pub open spec fn valid_ordinal(a:Arrival,n:nat)->bool { 0<=a.0<n }
pub open spec fn distinct(as_:Seq<Arrival>,i:int,j:int)->bool { as_[i].0!=as_[j].0 }
pub open spec fn valid_history(as_:Seq<Arrival>,n:nat)->bool {
    (forall|i:int| 0<=i<as_.len() ==> #[trigger] valid_ordinal(as_[i],n)) &&
    (forall|i:int,j:int| 0<=i<j<as_.len() ==> #[trigger] distinct(as_,i,j))
}
pub open spec fn ordinal_at(as_:Seq<Arrival>,i:int)->int { as_[i].0 }
pub open spec fn seen(as_:Seq<Arrival>,ordinal:int,k:nat)->bool {
    exists|i:int| 0<=i<k && #[trigger] ordinal_at(as_,i)==ordinal
}
pub open spec fn arrived(c:Collector,as_:Seq<Arrival>,i:int)->bool {
    c.0[as_[i].0]==Some(as_[i].1)
}
pub open spec fn absent_if_unseen(c:Collector,as_:Seq<Arrival>,ordinal:int,k:nat)->bool {
    !seen(as_,ordinal,k) ==> c.0[ordinal].is_none()
}
pub open spec fn run(n:nat,as_:Seq<Arrival>,k:nat)->Collector
    decreases k
{
    if k==0 { initial(n) }
    else { receive(run(n,as_,(k-1) as nat),as_[(k-1) as int]) }
}
pub proof fn lemma_run(n:nat,as_:Seq<Arrival>,k:nat)
    requires k<=as_.len(),valid_history(as_,n)
    ensures state_ok(run(n,as_,k),n),blocked(run(n,as_,k)),!run(n,as_,k).3,
        forall|i:int| 0<=i<k ==> #[trigger] arrived(run(n,as_,k),as_,i),
        forall|i:int| 0<=i<n ==> #[trigger] absent_if_unseen(run(n,as_,k),as_,i,k)
    decreases k
{
    if k==0 {
        lemma_initial(n);
        assert forall|i:int| 0<=i<n implies #[trigger] absent_if_unseen(run(n,as_,k),as_,i,k) by {
            assert(initial(n).0[i]==None::<Outcome>);
        }
    } else {
        let p=(k-1) as nat;let a=as_[p as int];lemma_run(n,as_,p);
        let old=run(n,as_,p);let new=run(n,as_,k);
        assert(valid_ordinal(a,n));
        if seen(as_,a.0,p) {
            let j=choose|j:int| 0<=j<p && #[trigger] ordinal_at(as_,j)==a.0;
            assert(distinct(as_,j,p as int));
        }
        assert(absent_if_unseen(old,as_,a.0,p));assert(old.0[a.0].is_none());
        lemma_receive(old,n,a);
        assert forall|i:int| 0<=i<k implies #[trigger] arrived(new,as_,i) by {
            if i!=p as int {
                assert(arrived(old,as_,i));assert(distinct(as_,i,p as int));
                assert(valid_ordinal(as_[i],n));
                assert(new.0[as_[i].0]==old.0[as_[i].0]);
            }
        }
        assert forall|i:int| 0<=i<n implies #[trigger] absent_if_unseen(new,as_,i,k) by {
            if !seen(as_,i,k) {
                if i==a.0 {
                    assert(exists|j:int| 0<=j<k && #[trigger] ordinal_at(as_,j)==i) by {
                        assert(ordinal_at(as_,p as int)==i);assert(0<=p<k);
                    }
                }
                if seen(as_,i,p) {
                    let j=choose|j:int| 0<=j<p && #[trigger] ordinal_at(as_,j)==i;
                    assert(exists|q:int| 0<=q<k && #[trigger] ordinal_at(as_,q)==i) by {
                        assert(ordinal_at(as_,j)==i);assert(0<=j<k);
                    }
                }
                assert(absent_if_unseen(old,as_,i,p));assert(new.0[i]==old.0[i]);
            }
        }
    }
}
pub open spec fn finalize(c:Collector,prior:Seq<int>)->Final {
    if !all_complete(c.0) { (0,prior,None) }
    else if c.1==c.0.len() { (1,c.2,None) }
    else { (2,prior,Some((c.1 as int,c.0[c.1 as int].unwrap().1))) }
}
pub open spec fn seal(c:Collector)->Collector {
    if all_complete(c.0) { (c.0,c.1,c.2,true) } else { c }
}
pub proof fn lemma_finalize(c:Collector,n:nat,prior:Seq<int>)
    requires state_ok(c,n),blocked(c)
    ensures !all_complete(c.0) ==> finalize(c,prior)==(0,prior,None),
        all_complete(c.0) && c.1==n ==> finalize(c,prior)==(1,c.2,None),
        all_complete(c.0) && c.1!=n ==>
            (finalize(c,prior)==(2,prior,Some((c.1 as int,c.0[c.1 as int].unwrap().1))) &&
             filled(c.0,c.1 as int) && !c.0[c.1 as int].unwrap().0),
        all_complete(c.0) ==> seal(c).3,
        forall|i:int| 0<=i<c.1 ==> #[trigger] prefix_item(c,i)
{
    if all_complete(c.0) && c.1!=n {
        assert(filled(c.0,c.1 as int));assert(!ready(c.0,c.1 as int));
    }
}
pub proof fn lemma_finished_history(n:nat,as_:Seq<Arrival>,prior:Seq<int>)
    requires valid_history(as_,n),forall|i:int| 0<=i<n ==> #[trigger] seen(as_,i,as_.len())
    ensures all_complete(run(n,as_,as_.len()).0),seal(run(n,as_,as_.len())).3,
        finalize(run(n,as_,as_.len()),prior).0!=0,
        (finalize(run(n,as_,as_.len()),prior).0==2 ==> finalize(run(n,as_,as_.len()),prior).1==prior)
{
    lemma_run(n,as_,as_.len());let c=run(n,as_,as_.len());
    assert forall|i:int| 0<=i<n implies #[trigger] filled(c.0,i) by {
        assert(seen(as_,i,as_.len()));
        let j=choose|j:int| 0<=j<as_.len() && #[trigger] ordinal_at(as_,j)==i;
        assert(arrived(c,as_,j));
    }
    lemma_finalize(c,n,prior);
}
pub proof fn lemma_missing_uncommitted(n:nat,as_:Seq<Arrival>,k:nat,missing:int,prior:Seq<int>)
    requires valid_history(as_,n),k<=as_.len(),0<=missing<n,!seen(as_,missing,k)
    ensures finalize(run(n,as_,k),prior)==(0,prior,None)
{
    lemma_run(n,as_,k);let c=run(n,as_,k);
    assert(absent_if_unseen(c,as_,missing,k));
    if all_complete(c.0) { assert(filled(c.0,missing)); }
}
pub open spec fn unordered_success()->Seq<Arrival> {
    seq![(2int,(true,3int)),(0int,(true,1int)),(1int,(true,2int))]
}
pub open spec fn unordered_errors()->Seq<Arrival> {
    seq![(1int,(false,77int)),(0int,(false,99int))]
}
pub proof fn lemma_unordered_witnesses()
    ensures run(3,unordered_success(),3).2==seq![1int,2int,3int],
        run(3,unordered_success(),3).1==3,
        run(2,unordered_errors(),2).1==0,
        run(2,unordered_errors(),2).0==seq![Some((false,99int)),Some((false,77int))]
{
    reveal_with_fuel(run,4);
    reveal_with_fuel(drain,5);
}
pub proof fn lemma_no_late_after_seal(c:Collector,a:Arrival)
    requires all_complete(c.0)
    ensures !allowed(seal(c),a)
{
}
} // verus
