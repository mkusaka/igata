use vstd::prelude::*;
use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod,lemma_mod_bound};
#[path="lpt.rs"] pub mod lpt;
verus! {
pub open spec fn sum(l:Seq<nat>,n:nat)->nat
    decreases n
{
    if n==0 { 0 } else { sum(l,(n-1) as nat)+l[(n-1) as int] }
}
pub proof fn lemma_sum_update(l:Seq<nat>,n:nat,k:int,w:nat)
    requires n<=l.len(),0<=k<l.len()
    ensures sum(l.update(k,l[k]+w),n)==sum(l,n)+if k<n { w } else { 0nat }
    decreases n
{
    if n>0 {
        let p=(n-1) as nat;
        lemma_sum_update(l,p,k,w);
        let u=l.update(k,l[k]+w);
        if k==p as int { assert(u[p as int]==l[p as int]+w); }
        else { assert(u[p as int]==l[p as int]); }
    }
}
pub proof fn lemma_element_bound(l:Seq<nat>,n:nat,i:int)
    requires 0<=i<n<=l.len()
    ensures l[i]<=sum(l,n)
    decreases n
{
    if i<(n-1) as int { lemma_element_bound(l,(n-1) as nat,i); }
}
pub proof fn lemma_initial_sum(k:nat,n:nat)
    requires n<=k
    ensures sum(lpt::initial(k).0,n)==0
    decreases n
{
    if n>0 {
        lemma_initial_sum(k,(n-1) as nat);
        assert(lpt::initial(k).0[(n-1) as int]==0);
    }
}
pub proof fn lemma_global_assignment(k:nat,jobs:Seq<lpt::Job>,m:nat,n:nat)
    requires k>0,n<=jobs.len(),forall|i:int| 0<=i<jobs.len() ==> #[trigger] lpt::weight_ok(jobs,m,i)
    ensures sum(lpt::run(k,jobs,n).0,k)==lpt::weight_sum(jobs,n)
    decreases n
{
    if n==0 { lemma_initial_sum(k,k); }
    else {
        let p=(n-1) as nat;
        lemma_global_assignment(k,jobs,m,p);
        lpt::lemma_run(k,jobs,m,p);
        let old=lpt::run(k,jobs,p);let next=lpt::run(k,jobs,n);
        lpt::lemma_min_index(old.0,k);
        let selected=lpt::min_index(old.0,k);
        lemma_sum_update(old.0,k,selected,jobs[p as int].1);
        assert(next.0==old.0.update(selected,old.0[selected]+jobs[p as int].1));
    }
}
pub proof fn lemma_weight_prefix(jobs:Seq<lpt::Job>,p:nat,n:nat)
    requires p<=n<=jobs.len()
    ensures lpt::weight_sum(jobs,p)<=lpt::weight_sum(jobs,n)
    decreases n-p
{
    if p<n { lemma_weight_prefix(jobs,p,(n-1) as nat); }
}
pub open spec fn next_bound(k:nat,jobs:Seq<lpt::Job>,n:nat,i:int,s:nat)->bool {
    lpt::run(k,jobs,n).0[i]+jobs[n as int].1<=s
}
pub proof fn lemma_next_load_bound(k:nat,jobs:Seq<lpt::Job>,m:nat,n:nat,s:nat,machine_max:nat)
    requires k>0,n<jobs.len(),s<=machine_max,lpt::weight_sum(jobs,jobs.len())<=s,
        forall|i:int| 0<=i<jobs.len() ==> #[trigger] lpt::weight_ok(jobs,m,i)
    ensures forall|i:int| 0<=i<k ==> #[trigger] next_bound(k,jobs,n,i,s),
            forall|i:int| 0<=i<k ==> #[trigger] next_bound(k,jobs,n,i,machine_max)
{
    lpt::lemma_run(k,jobs,m,n);
    lemma_global_assignment(k,jobs,m,n);lemma_weight_prefix(jobs,n+1,jobs.len());
    let old=lpt::run(k,jobs,n);
    assert forall|i:int| 0<=i<k implies #[trigger] next_bound(k,jobs,n,i,s) by {
        lemma_element_bound(old.0,k,i);
        assert(lpt::weight_sum(jobs,n+1)==lpt::weight_sum(jobs,n)+jobs[n as int].1);
    }
    assert forall|i:int| 0<=i<k implies #[trigger] next_bound(k,jobs,n,i,machine_max) by {
        assert(next_bound(k,jobs,n,i,s));
    }
}
pub open spec fn capped(l:Seq<nat>,cap:nat,i:int)->bool { l[i]<=cap }
pub proof fn lemma_sum_cap(l:Seq<nat>,n:nat,cap:nat)
    requires n<=l.len(),forall|i:int| 0<=i<l.len() ==> #[trigger] capped(l,cap,i)
    ensures sum(l,n)<=n*cap
    decreases n
{
    if n>0 {
        let p=(n-1) as nat;
        lemma_sum_cap(l,p,cap);
        assert(capped(l,cap,p as int));
        assert(p*cap+cap==n*cap) by(nonlinear_arith) requires n>0,p==n-1;
    }
}
pub open spec fn u64max()->nat { 18446744073709551615 }
pub open spec fn u128max()->nat { 340282366920938463463374607431768211455 }
pub proof fn lemma_u128_sum_of_u64(l:Seq<nat>)
    requires l.len()<=u64max(),forall|i:int| 0<=i<l.len() ==> #[trigger] capped(l,u64max(),i)
    ensures sum(l,l.len())<=u128max()
{
    lemma_sum_cap(l,l.len(),u64max());
    assert(l.len()*u64max()<=u64max()*u64max()) by(nonlinear_arith)
        requires l.len()<=u64max();
    assert(u64max()*u64max()<=u128max());
}
pub open spec fn rounded_numerator(hot:int,total:int,l:int)->int {
    hot*l+total/2
}
pub proof fn lemma_round_numerator_bound(hot:int,total:int,l:int,cap:int)
    requires 0<=hot<=total,0<total,0<=l<=256,0<=cap,total<=cap/(l+1)
    ensures 0<=hot*l<=cap,
            0<=total/2<=cap,0<=rounded_numerator(hot,total,l)<=cap
{
    let q=cap/(l+1);
    lemma_fundamental_div_mod(cap,l+1);lemma_mod_bound(cap,l+1);
    assert(q*(l+1)<=cap) by(nonlinear_arith)
        requires cap==(l+1)*q+cap%(l+1),cap%(l+1)>=0;
    assert(total*(l+1)<=q*(l+1)) by(nonlinear_arith)
        requires total<=q,l>=0;
    lemma_fundamental_div_mod(total,2);lemma_mod_bound(total,2);
    assert(0<=total/2<=total);
    assert(0<=hot*l<=total*l) by(nonlinear_arith)
        requires 0<=hot<=total,l>=0;
    assert(total*l+total==total*(l+1)) by(nonlinear_arith);
    assert(total*(l+1)<=cap);
}
pub proof fn lemma_round_u128(hot:int,total:int,l:int)
    requires 0<=hot<=total,0<total,0<=l<=256,total<=u128max() as int/(l+1)
    ensures 0<=rounded_numerator(hot,total,l)<=u128max()
{
    lemma_round_numerator_bound(hot,total,l,u128max() as int);
}
} // verus
