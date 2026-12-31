use vstd::prelude::*;
verus! {
pub type Body=(int,nat); // exact ordinal token, nonnegative encoded bytes
pub open spec fn tail(s:Seq<Body>)->Seq<Body> { s.subrange(1,s.len() as int) }
pub open spec fn encoded_sum(s:Seq<Body>,n:nat)->nat
    decreases n
{
    if n==0 { 0 } else { s[0].1+encoded_sum(tail(s),(n-1) as nat) }
}
pub open spec fn fit_count(s:Seq<Body>,cap:nat,budget:nat)->nat
    decreases cap
{
    if cap==0 || s.len()==0 || s[0].1>budget { 0 }
    else { 1+fit_count(tail(s),(cap-1) as nat,(budget-s[0].1) as nat) }
}
pub open spec fn greedy_count(s:Seq<Body>,cap:nat,budget:nat)->nat {
    if cap==0 || s.len()==0 { 0 }
    else if s[0].1>budget { 1 }
    else { fit_count(s,cap,budget) }
}
pub proof fn lemma_fit(s:Seq<Body>,cap:nat,budget:nat)
    ensures fit_count(s,cap,budget)<=cap,
            fit_count(s,cap,budget)<=s.len(),
            encoded_sum(s,fit_count(s,cap,budget))<=budget,
            fit_count(s,cap,budget)<cap && fit_count(s,cap,budget)<s.len()
              ==> encoded_sum(s,fit_count(s,cap,budget))+s[fit_count(s,cap,budget) as int].1>budget
    decreases cap
{
    if cap>0 && s.len()>0 && s[0].1<=budget {
        let t=tail(s);let restcap=(cap-1) as nat;let restbudget=(budget-s[0].1) as nat;
        lemma_fit(t,restcap,restbudget);
        let f=fit_count(t,restcap,restbudget);
        assert(t.len()==s.len()-1);
        assert(fit_count(s,cap,budget)==f+1);
        assert(encoded_sum(s,f+1)==s[0].1+encoded_sum(t,f));
        if fit_count(s,cap,budget)<cap && fit_count(s,cap,budget)<s.len() {
            assert(f<restcap && f<t.len());
            assert(t[f as int]==s[(f+1) as int]);
        }
    }
}
pub proof fn lemma_greedy(s:Seq<Body>,cap:nat,budget:nat)
    ensures greedy_count(s,cap,budget)<=cap,
            greedy_count(s,cap,budget)<=s.len(),
            cap>0 && s.len()>0 ==> greedy_count(s,cap,budget)>0,
            greedy_count(s,cap,budget)>0 ==> encoded_sum(s,greedy_count(s,cap,budget))<=budget ||
                (greedy_count(s,cap,budget)==1 && s[0].1>budget),
            greedy_count(s,cap,budget)<cap && greedy_count(s,cap,budget)<s.len()
              ==> encoded_sum(s,greedy_count(s,cap,budget))+s[greedy_count(s,cap,budget) as int].1>budget
{
    if cap>0 && s.len()>0 {
        if s[0].1>budget {
            assert(greedy_count(s,cap,budget)==1);
            reveal_with_fuel(encoded_sum,2);
            assert(encoded_sum(tail(s),0)==0);
            assert(encoded_sum(s,1)==s[0].1);
        } else {
            lemma_fit(s,cap,budget);
            assert(greedy_count(s,cap,budget)==fit_count(s,cap,budget));
            assert(fit_count(s,cap,budget)==1+fit_count(tail(s),(cap-1) as nat,(budget-s[0].1) as nat));
        }
    }
}
pub proof fn lemma_prefix_sum(s:Seq<Body>,n:nat)
    requires n<=s.len()
    ensures encoded_sum(s.subrange(0,n as int),n)==encoded_sum(s,n)
    decreases n
{
    if n>0 {
        let head=s.subrange(0,n as int);
        let prev=(n-1) as nat;
        assert(head[0]==s[0]);
        assert(tail(head) =~= tail(s).subrange(0,prev as int));
        lemma_prefix_sum(tail(s),prev);
    }
}
pub open spec fn batch_ok(cap:nat,budget:nat,b:Seq<Body>)->bool {
    0<b.len()<=cap && (encoded_sum(b,b.len())<=budget || (b.len()==1 && b[0].1>budget))
}
pub open spec fn partition(s:Seq<Body>,cap:nat,budget:nat,steps:nat)->Seq<Seq<Body>>
    decreases steps
{
    if steps==0 || s.len()==0 || cap==0 { Seq::empty() }
    else {
        let n=greedy_count(s,cap,budget);
        seq![s.subrange(0,n as int)]+partition(s.subrange(n as int,s.len() as int),cap,budget,(steps-1) as nat)
    }
}
pub open spec fn flatten(chunks:Seq<Seq<Body>>)->Seq<Body>
    decreases chunks.len()
{
    if chunks.len()==0 { Seq::empty() }
    else { chunks[0]+flatten(chunks.subrange(1,chunks.len() as int)) }
}
pub proof fn lemma_partition(s:Seq<Body>,cap:nat,budget:nat,steps:nat)
    requires cap>0,steps>=s.len()
    ensures flatten(partition(s,cap,budget,steps))==s,
            forall|i:int| 0<=i<partition(s,cap,budget,steps).len()
               ==> #[trigger] batch_ok(cap,budget,partition(s,cap,budget,steps)[i])
    decreases steps
{
    if s.len()==0 {
        assert(s =~= Seq::<Body>::empty());
    } else {
        assert(steps>0);
        lemma_greedy(s,cap,budget);
        let n=greedy_count(s,cap,budget);
        assert(0<n<=s.len());
        let head=s.subrange(0,n as int);let rest=s.subrange(n as int,s.len() as int);
        lemma_prefix_sum(s,n);
        assert(head.len()==n && head[0]==s[0]);
        assert(batch_ok(cap,budget,head));
        assert(rest.len()<s.len());
        lemma_partition(rest,cap,budget,(steps-1) as nat);
        let tailparts=partition(rest,cap,budget,(steps-1) as nat);
        let chunks=partition(s,cap,budget,steps);
        assert(chunks==seq![head]+tailparts);
        assert(chunks.subrange(1,chunks.len() as int) =~= tailparts);
        assert(head+rest =~= s);
        assert forall|i:int| 0<=i<chunks.len() implies #[trigger] batch_ok(cap,budget,chunks[i]) by {
            if i==0 { assert(chunks[i]==head); }
            else { assert(chunks[i]==tailparts[i-1]); assert(batch_ok(cap,budget,tailparts[i-1])); }
        }
    }
}
pub open spec fn witness()->Seq<Body> { seq![(0int,9nat),(1int,3nat),(2int,5nat)] }
pub proof fn lemma_concrete_witness()
    ensures greedy_count(witness(),2,8)==1,
            flatten(partition(witness(),2,8,3))==witness(),
            partition(witness(),2,8,3).len()==2,
            partition(witness(),2,8,3)[0]==seq![(0int,9nat)],
            partition(witness(),2,8,3)[1]==seq![(1int,3nat),(2int,5nat)]
{
    let s=witness();
    lemma_greedy(s,2,8);
    lemma_partition(s,2,8,3);
    reveal_with_fuel(fit_count,3);
    reveal_with_fuel(partition,4);
    assert(s.subrange(1,3) =~= seq![(1int,3nat),(2int,5nat)]);
    assert(greedy_count(s.subrange(1,3),2,8)==2);
    let head=s.subrange(0,1);
    let t=s.subrange(1,3);
    assert(head =~= seq![(0int,9nat)]);
    assert(t =~= seq![(1int,3nat),(2int,5nat)]);
    assert(t.subrange(0,2) =~= t);
    assert(t.subrange(2,2) =~= Seq::<Body>::empty());
    assert(partition(t.subrange(2,2),2,8,1)==Seq::<Seq<Body>>::empty());
    assert(partition(t,2,8,2)==seq![t.subrange(0,2)]+partition(t.subrange(2,2),2,8,1));
    assert(partition(t,2,8,2) =~= seq![t]);
    assert(partition(s,2,8,3)==seq![head]+partition(t,2,8,2));
    assert(partition(s,2,8,3) =~= seq![head,t]);
    assert(partition(s,2,8,3) =~= seq![seq![(0int,9nat)],seq![(1int,3nat),(2int,5nat)]]);
}
} // verus
