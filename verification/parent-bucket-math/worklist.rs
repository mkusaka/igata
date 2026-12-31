use vstd::prelude::*;
verus! {
pub type Id = int;
pub type Event = Option<Id>;
pub type Action = (int,int); // 0 push id; 1 drain signature; 2 pop
pub type Eager = (Seq<Id>, Seq<Seq<Id>>, Seq<Event>);
pub type Lazy = (Seq<Id>, Seq<bool>, Seq<Event>);

pub open spec fn action_ok(base:Seq<Seq<Id>>,a:Action)->bool {
    a.0==0 || (a.0==1 && 0<=a.1<base.len()) || a.0==2
}
pub open spec fn projected(base:Seq<Seq<Id>>,l:Lazy,i:int)->Seq<Id> {
    if l.1[i] { Seq::empty() } else { base[i] }
}
pub open spec fn bucket_rel(base:Seq<Seq<Id>>,e:Eager,l:Lazy,i:int)->bool {
    e.1[i]==projected(base,l,i)
}
pub open spec fn equivalent(base:Seq<Seq<Id>>,e:Eager,l:Lazy)->bool {
    e.0==l.0 && e.2==l.2 && e.1.len()==base.len() && l.1.len()==base.len() &&
    forall|i:int| 0<=i<base.len() ==> #[trigger] bucket_rel(base,e,l,i)
}
pub open spec fn remove_last(p:Seq<Id>)->Seq<Id> {
    if p.len()==0 { p } else { p.subrange(0,p.len() as int-1) }
}
pub open spec fn observed(p:Seq<Id>)->Event {
    if p.len()==0 { None } else { Some(p[p.len() as int-1]) }
}
pub open spec fn eager_step(e:Eager,a:Action)->Eager {
    if a.0==0 { (e.0.push(a.1), e.1, e.2) }
    else if a.0==1 { (e.0+e.1[a.1],e.1.update(a.1,Seq::empty()),e.2) }
    else if a.0==2 { (remove_last(e.0),e.1,e.2.push(observed(e.0))) }
    else { e }
}
pub open spec fn lazy_step(base:Seq<Seq<Id>>,l:Lazy,a:Action)->Lazy {
    if a.0==0 { (l.0.push(a.1), l.1, l.2) }
    else if a.0==1 { (l.0+projected(base,l,a.1),l.1.update(a.1,true),l.2) }
    else if a.0==2 { (remove_last(l.0),l.1,l.2.push(observed(l.0))) }
    else { l }
}
pub proof fn lemma_step(base:Seq<Seq<Id>>,e:Eager,l:Lazy,a:Action)
    requires equivalent(base,e,l),action_ok(base,a)
    ensures equivalent(base,eager_step(e,a),lazy_step(base,l,a))
{
    let ee=eager_step(e,a);
    let ll=lazy_step(base,l,a);
    if a.0==1 {
        assert(0<=a.1<base.len());
        assert(bucket_rel(base,e,l,a.1));
    }
    assert(ee.0==ll.0 && ee.2==ll.2);
    assert(ee.1.len()==base.len() && ll.1.len()==base.len());
    assert forall|i:int| 0<=i<base.len() implies #[trigger] bucket_rel(base,ee,ll,i) by {
        if a.0==1 && i==a.1 {
            assert(ee.1[i]==Seq::<Id>::empty());
            assert(ll.1[i]);
        } else {
            assert(bucket_rel(base,e,l,i));
            assert(ee.1[i]==e.1[i] && ll.1[i]==l.1[i]);
        }
    }
}
pub open spec fn eager_run(e:Eager,acts:Seq<Action>,n:nat)->Eager
    decreases n
{
    if n==0 { e }
    else { eager_step(eager_run(e,acts,(n-1) as nat),acts[(n-1) as int]) }
}
pub open spec fn lazy_run(base:Seq<Seq<Id>>,l:Lazy,acts:Seq<Action>,n:nat)->Lazy
    decreases n
{
    if n==0 { l }
    else { lazy_step(base,lazy_run(base,l,acts,(n-1) as nat),acts[(n-1) as int]) }
}
pub proof fn lemma_run(base:Seq<Seq<Id>>,e:Eager,l:Lazy,acts:Seq<Action>,n:nat)
    requires equivalent(base,e,l),n<=acts.len(),
             forall|j:int| 0<=j<acts.len() ==> #[trigger] action_ok(base,acts[j])
    ensures equivalent(base,eager_run(e,acts,n),lazy_run(base,l,acts,n)),
            eager_run(e,acts,n).2==lazy_run(base,l,acts,n).2
    decreases n
{
    if n>0 {
        lemma_run(base,e,l,acts,(n-1) as nat);
        assert(action_ok(base,acts[(n-1) as int]));
        lemma_step(base,eager_run(e,acts,(n-1) as nat),lazy_run(base,l,acts,(n-1) as nat),acts[(n-1) as int]);
    }
}
pub proof fn lemma_initial(base:Seq<Seq<Id>>,p:Seq<Id>)
    ensures equivalent(base,(p,base,Seq::<Event>::empty()),(p,Seq::new(base.len(),|i:int| false),Seq::<Event>::empty()))
{
    let e=(p,base,Seq::<Event>::empty());
    let l=(p,Seq::new(base.len(),|i:int| false),Seq::<Event>::empty());
    assert(l.1.len()==base.len());
    assert forall|i:int| 0<=i<base.len() implies #[trigger] bucket_rel(base,e,l,i) by {
        assert(!l.1[i]);
    }
}
pub proof fn lemma_drain_idempotent(base:Seq<Seq<Id>>,e:Eager,l:Lazy,sig:int)
    requires equivalent(base,e,l),0<=sig<base.len()
    ensures eager_step(eager_step(e,(1int,sig)),(1int,sig)).0==eager_step(e,(1int,sig)).0,
            lazy_step(base,lazy_step(base,l,(1int,sig)),(1int,sig)).0==lazy_step(base,l,(1int,sig)).0
{
    let ee=eager_step(e,(1int,sig));
    let ll=lazy_step(base,l,(1int,sig));
    assert(ee.1[sig]==Seq::<Id>::empty());
    assert(ll.1[sig]);
    assert(ee.0+Seq::<Id>::empty() =~= ee.0);
    assert(ll.0+Seq::<Id>::empty() =~= ll.0);
}
pub proof fn lemma_observer_lifo(p:Seq<Id>)
    requires p.len()>0
    ensures observed(p)==Some(p[p.len() as int-1]),
            remove_last(p).len()==p.len()-1,
            remove_last(p).push(p[p.len() as int-1])==p
{
    assert(remove_last(p).push(p[p.len() as int-1]) =~= p);
}
pub proof fn lemma_duplicate_order_witness()
    ensures observed(seq![1int,4int,4int,7int])==Some(7int),
            observed(remove_last(seq![1int,4int,4int,7int]))==Some(4int),
            observed(remove_last(remove_last(seq![1int,4int,4int,7int])))==Some(4int),
            observed(remove_last(remove_last(remove_last(seq![1int,4int,4int,7int]))))==Some(1int),
            observed(Seq::<Id>::empty())==None::<Id>
{
    assert(remove_last(seq![1int,4int,4int,7int]) =~= seq![1int,4int,4int]);
    assert(remove_last(seq![1int,4int,4int]) =~= seq![1int,4int]);
    assert(remove_last(seq![1int,4int]) =~= seq![1int]);
}
pub proof fn lemma_nonvacuous_drain()
    ensures eager_step((seq![1int],seq![seq![4int,4int,7int]],Seq::<Event>::empty()),(1int,0int)).0 == seq![1int,4int,4int,7int]
{
    let e=(seq![1int],seq![seq![4int,4int,7int]],Seq::<Event>::empty());
    assert(e.1[0]==seq![4int,4int,7int]);
    assert(eager_step(e,(1int,0int)).0 =~= seq![1int,4int,4int,7int]);
}
} // verus
