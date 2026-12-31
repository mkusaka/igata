use vstd::prelude::*;
verus! {
pub type AppendEvent=(int,int); // signature index and id, duplicate events allowed

pub open spec fn event_valid(k:nat,x:AppendEvent)->bool { 0<=x.0<k }
pub open spec fn valid_events(k:nat,ev:Seq<AppendEvent>)->bool {
    forall|i:int| 0<=i<ev.len() ==> #[trigger] event_valid(k,ev[i])
}
pub open spec fn empty_buckets(k:nat)->Seq<Seq<int>> {
    Seq::new(k,|i:int| Seq::<int>::empty())
}
pub open spec fn push_event(b:Seq<Seq<int>>,x:AppendEvent)->Seq<Seq<int>> {
    b.update(x.0,b[x.0].push(x.1))
}
pub open spec fn eager_prefix(k:nat,ev:Seq<AppendEvent>,n:nat)->Seq<Seq<int>>
    decreases n
{
    if n==0 { empty_buckets(k) }
    else { push_event(eager_prefix(k,ev,(n-1) as nat),ev[(n-1) as int]) }
}
pub open spec fn stable_filter_prefix(ev:Seq<AppendEvent>,s:int,n:nat)->Seq<int>
    decreases n
{
    if n==0 { Seq::empty() }
    else if ev[(n-1) as int].0==s {
        stable_filter_prefix(ev,s,(n-1) as nat).push(ev[(n-1) as int].1)
    } else { stable_filter_prefix(ev,s,(n-1) as nat) }
}
pub open spec fn matches_projection(b:Seq<Seq<int>>,ev:Seq<AppendEvent>,n:nat,s:int)->bool {
    b[s]==stable_filter_prefix(ev,s,n)
}
pub proof fn lemma_all_prefixes(k:nat,ev:Seq<AppendEvent>,n:nat)
    requires valid_events(k,ev), n<=ev.len()
    ensures eager_prefix(k,ev,n).len()==k,
            forall|s:int| 0<=s<k ==> #[trigger] matches_projection(eager_prefix(k,ev,n),ev,n,s)
    decreases n
{
    if n==0 {
        assert forall|s:int| 0<=s<k implies #[trigger] matches_projection(eager_prefix(k,ev,n),ev,n,s) by {
            assert(empty_buckets(k)[s]==Seq::<int>::empty());
        }
    } else {
        let prev=(n-1) as nat;
        lemma_all_prefixes(k,ev,prev);
        let b=eager_prefix(k,ev,prev);
        let x=ev[prev as int];
        let next=eager_prefix(k,ev,n);
        assert(event_valid(k,x));
        assert(next.len()==k);
        assert forall|s:int| 0<=s<k implies #[trigger] matches_projection(next,ev,n,s) by {
            assert(matches_projection(b,ev,prev,s));
            if s==x.0 {
                assert(next[s]==b[s].push(x.1));
            } else {
                assert(next[s]==b[s]);
            }
        }
    }
}
pub proof fn lemma_filter_concatenation(a:Seq<AppendEvent>,b:Seq<AppendEvent>,s:int,n:nat)
    requires n<=b.len()
    ensures stable_filter_prefix(a+b,s,a.len()+n)
            ==stable_filter_prefix(a,s,a.len())+stable_filter_prefix(b,s,n)
    decreases n
{
    if n==0 {
        assert(a.subrange(0,a.len() as int) =~= a);
        assert((a+b).subrange(0,a.len() as int) =~= a);
        lemma_filter_unchanged_prefix(a,a+b,s,a.len());
        assert(stable_filter_prefix(a,s,a.len())+Seq::<int>::empty() =~= stable_filter_prefix(a,s,a.len()));
    } else {
        let prev=(n-1) as nat;
        lemma_filter_concatenation(a,b,s,prev);
        assert((a+b)[(a.len()+prev) as int]==b[prev as int]);
        if b[prev as int].0==s {
            let x=stable_filter_prefix(a,s,a.len());
            let y=stable_filter_prefix(b,s,prev);
            let z=b[prev as int].1;
            assert((x+y).push(z) =~= x+y.push(z));
        }
    }
}
pub proof fn lemma_filter_unchanged_prefix(a:Seq<AppendEvent>,b:Seq<AppendEvent>,s:int,n:nat)
    requires n<=a.len(),n<=b.len(),a.subrange(0,n as int)==b.subrange(0,n as int)
    ensures stable_filter_prefix(a,s,n)==stable_filter_prefix(b,s,n)
    decreases n
{
    if n>0 {
        let p=(n-1) as nat;
        assert(p<n);
        assert(a.subrange(0,n as int).len()==n && b.subrange(0,n as int).len()==n);
        assert(a.subrange(0,n as int)[p as int]==a[p as int]);
        assert(b.subrange(0,n as int)[p as int]==b[p as int]);
        assert(a.subrange(0,n as int)[p as int]==b.subrange(0,n as int)[p as int]);
        assert(a[p as int]==b[p as int]);
        assert(a.subrange(0,p as int) =~= b.subrange(0,p as int));
        lemma_filter_unchanged_prefix(a,b,s,p);
    }
}
pub open spec fn witness()->Seq<AppendEvent> {
    seq![(2int,9int),(1int,42int),(2int,2int),(2int,9int),(1int,3int),(2int,7int)]
}
pub proof fn lemma_nonvacuous_ordered_witness()
    ensures valid_events(3,witness()),
            stable_filter_prefix(witness(),2,6)==seq![9int,2int,9int,7int],
            stable_filter_prefix(witness(),1,6)==seq![42int,3int],
            stable_filter_prefix(witness(),0,6)==Seq::<int>::empty(),
            eager_prefix(3,witness(),6)[2]==seq![9int,2int,9int,7int]
{
    let ev=witness();
    assert forall|i:int| 0<=i<ev.len() implies #[trigger] event_valid(3,ev[i]) by {
        if i==0 || i==2 || i==3 || i==5 { assert(ev[i].0==2); }
        else { assert(i==1 || i==4); assert(ev[i].0==1); }
    }
    reveal_with_fuel(stable_filter_prefix,7);
    assert(stable_filter_prefix(ev,2,6) =~= seq![9int,2int,9int,7int]);
    assert(stable_filter_prefix(ev,1,6) =~= seq![42int,3int]);
    assert(stable_filter_prefix(ev,0,6) =~= Seq::<int>::empty());
    lemma_all_prefixes(3,ev,6);
    assert(matches_projection(eager_prefix(3,ev,6),ev,6,2));
}
} // verus
