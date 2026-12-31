use vstd::prelude::*;
use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod,lemma_mod_bound};
#[path="lpt.rs"] pub mod lpt;
verus! {
pub type Classified=(lpt::Job,bool); // exact input job token, weight and class
pub type Classes=(Seq<lpt::Job>,Seq<lpt::Job>);

pub open spec fn lower_bound(l:int,c:int)->int {
    if l-c>1 { l-c } else { 1 }
}
pub open spec fn upper_bound(l:int,h:int)->int {
    if h<l-1 { h } else { l-1 }
}
pub open spec fn share(hot:int,total:int,l:int)->int {
    (hot*l+total/2)/total
}
pub open spec fn clamp(q:int,lo:int,hi:int)->int {
    if q<lo { lo } else if q>hi { hi } else { q }
}
pub open spec fn budget(h:int,c:int,l:int,hot:int,total:int)->int {
    clamp(share(hot,total,l),lower_bound(l,c),upper_bound(l,h))
}
pub proof fn lemma_feasible_bounds(h:int,c:int,l:int,q:int)
    requires h>0,c>0,2<=l<=h+c
    ensures lower_bound(l,c)<=upper_bound(l,h),
        1<=clamp(q,lower_bound(l,c),upper_bound(l,h))<=h,
        1<=l-clamp(q,lower_bound(l,c),upper_bound(l,h))<=c,
        clamp(q,lower_bound(l,c),upper_bound(l,h)) + (l-clamp(q,lower_bound(l,c),upper_bound(l,h)))==l
{
}
pub proof fn lemma_round_share(hot:int,total:int,l:int)
    requires total>0,0<=hot<=total,l>=0
    ensures 0<=share(hot,total,l)<=l,
        -(total/2) <= share(hot,total,l)*total-hot*l,
        share(hot,total,l)*total-hot*l <= total/2,
        2*(share(hot,total,l)*total-hot*l) >= -total,
        2*(share(hot,total,l)*total-hot*l) <= total
{
    let half=total/2;
    let scaled=hot*l;
    let q=share(hot,total,l);
    let r=(scaled+half)%total;
    lemma_fundamental_div_mod(total,2);
    lemma_mod_bound(total,2);
    assert(0<=half<total && 2*half<=total<2*half+2);
    assert(0<=scaled<=total*l) by(nonlinear_arith)
        requires 0<=hot<=total,l>=0,scaled==hot*l;
    lemma_fundamental_div_mod(scaled+half,total);
    lemma_mod_bound(scaled+half,total);
    assert(0<=r<total && q*total+r==scaled+half);
    if q<0 {
        assert(q*total<=-total) by(nonlinear_arith)
            requires q<0,total>0;
        assert(q*total+r<0);
    } else if q>l {
        assert(q*total >= l*total+total) by(nonlinear_arith)
            requires q>l,total>0;
        assert(q*total+r>scaled+half);
    }
    assert(q*total-scaled==half-r);
    assert(-half<=half-r<=half);
}
pub proof fn lemma_budget(h:int,c:int,l:int,hot:int,total:int)
    requires h>0,c>0,2<=l<=h+c,total>0,0<=hot<=total
    ensures 1<=budget(h,c,l,hot,total)<=h,
            1<=l-budget(h,c,l,hot,total)<=c,
            0<=share(hot,total,l)<=l
{
    lemma_round_share(hot,total,l);
    lemma_feasible_bounds(h,c,l,share(hot,total,l));
}

pub open spec fn split(xs:Seq<Classified>,n:nat)->Classes
    decreases n
{
    if n==0 { (Seq::empty(),Seq::empty()) }
    else {
        let p=split(xs,(n-1) as nat);
        let x=xs[(n-1) as int];
        if x.1 { (p.0.push(x.0),p.1) } else { (p.0,p.1.push(x.0)) }
    }
}
pub open spec fn total_weight(xs:Seq<Classified>,n:nat)->nat
    decreases n
{
    if n==0 { 0 } else { total_weight(xs,(n-1) as nat)+xs[(n-1) as int].0.1 }
}
pub open spec fn position_matches(xs:Seq<Classified>,s:Classes,i:int)->bool {
    let p=split(xs,i as nat);
    if xs[i].1 {
        p.0.len()<s.0.len() && s.0[p.0.len() as int]==xs[i].0
    } else {
        p.1.len()<s.1.len() && s.1[p.1.len() as int]==xs[i].0
    }
}
pub open spec fn valid_weight(x:lpt::Job,m:nat)->bool {
    x.1>0 && x.1<=m
}
pub proof fn lemma_split(xs:Seq<Classified>,n:nat,m:nat)
    requires n<=xs.len(), forall|i:int| 0<=i<xs.len() ==> #[trigger] valid_weight(xs[i].0,m)
    ensures split(xs,n).0.len()+split(xs,n).1.len()==n,
            lpt::weight_sum(split(xs,n).0,split(xs,n).0.len())+lpt::weight_sum(split(xs,n).1,split(xs,n).1.len())==total_weight(xs,n),
            forall|i:int| 0<=i<n ==> #[trigger] position_matches(xs,split(xs,n),i),
            forall|i:int| 0<=i<split(xs,n).0.len() ==> #[trigger] valid_weight(split(xs,n).0[i],m),
            forall|i:int| 0<=i<split(xs,n).1.len() ==> #[trigger] valid_weight(split(xs,n).1[i],m)
    decreases n
{
    if n==0 {}
    else {
        let p=(n-1) as nat;
        lemma_split(xs,p,m);
        let old=split(xs,p);let next=split(xs,n);let x=xs[p as int];
        assert(valid_weight(x.0,m));
        if x.1 {
            lpt::lemma_sum_append(old.0,x.0,old.0.len());
            assert(next.0==old.0.push(x.0) && next.1==old.1);
            assert(lpt::weight_sum(next.0,next.0.len())==lpt::weight_sum(old.0,old.0.len())+x.0.1);
        } else {
            lpt::lemma_sum_append(old.1,x.0,old.1.len());
            assert(next.1==old.1.push(x.0) && next.0==old.0);
            assert(lpt::weight_sum(next.1,next.1.len())==lpt::weight_sum(old.1,old.1.len())+x.0.1);
        }
        assert forall|i:int| 0<=i<n implies #[trigger] position_matches(xs,next,i) by {
            if i!=p as int {
                assert(position_matches(xs,old,i));
                let seen=split(xs,i as nat);
                if xs[i].1 {
                    assert(next.0[seen.0.len() as int]==old.0[seen.0.len() as int]);
                } else {
                    assert(next.1[seen.1.len() as int]==old.1[seen.1.len() as int]);
                }
            }
        }
        assert forall|i:int| 0<=i<next.0.len() implies #[trigger] valid_weight(next.0[i],m) by {
            if i==old.0.len() as int { assert(next.0[i]==x.0); }
            else { assert(valid_weight(old.0[i],m));assert(next.0[i]==old.0[i]); }
        }
        assert forall|i:int| 0<=i<next.1.len() implies #[trigger] valid_weight(next.1[i],m) by {
            if i==old.1.len() as int { assert(next.1[i]==x.0); }
            else { assert(valid_weight(old.1[i],m));assert(next.1[i]==old.1[i]); }
        }
    }
}
pub proof fn lemma_prefix_monotone(xs:Seq<Classified>,p:nat,n:nat)
    requires p<=n<=xs.len()
    ensures split(xs,p).0.len()<=split(xs,n).0.len(),split(xs,p).1.len()<=split(xs,n).1.len()
    decreases n-p
{
    if p<n { lemma_prefix_monotone(xs,p,(n-1) as nat); }
}
pub proof fn lemma_class_ordinals(xs:Seq<Classified>,i:int,j:int)
    requires 0<=i<j<xs.len(),xs[i].1==xs[j].1
    ensures if xs[i].1 {
        split(xs,i as nat).0.len()<split(xs,j as nat).0.len()
    } else {
        split(xs,i as nat).1.len()<split(xs,j as nat).1.len()
    }
{
    let p=(i+1) as nat;
    lemma_prefix_monotone(xs,p,j as nat);
    if xs[i].1 { assert(split(xs,p).0.len()==split(xs,i as nat).0.len()+1); }
    else { assert(split(xs,p).1.len()==split(xs,i as nat).1.len()+1); }
}
pub proof fn lemma_class_weights(jobs:Seq<lpt::Job>,m:nat)
    requires jobs.len()>0,forall|i:int| 0<=i<jobs.len() ==> #[trigger] valid_weight(jobs[i],m)
    ensures lpt::weight_sum(jobs,jobs.len())>0,
        forall|i:int| 0<=i<jobs.len() ==> #[trigger] lpt::weight_ok(jobs,m,i),
        forall|i:int| 0<=i<jobs.len() ==> #[trigger] lpt::positive_weight(jobs,i)
{
    assert(valid_weight(jobs[(jobs.len()-1) as int],m));
    assert(lpt::weight_sum(jobs,jobs.len())==lpt::weight_sum(jobs,(jobs.len()-1) as nat)+jobs[(jobs.len()-1) as int].1);
    assert forall|i:int| 0<=i<jobs.len() implies #[trigger] lpt::weight_ok(jobs,m,i) by {
        assert(valid_weight(jobs[i],m));
    }
    assert forall|i:int| 0<=i<jobs.len() implies #[trigger] lpt::positive_weight(jobs,i) by {
        assert(valid_weight(jobs[i],m));
    }
}
pub open spec fn occupied(st:lpt::State,i:int)->bool { st.1[i].len()>0 }
pub proof fn lemma_occupied(k:nat,jobs:Seq<lpt::Job>,m:nat,n:nat)
    requires k>0,k<=n<=jobs.len(),
        forall|i:int| 0<=i<jobs.len() ==> #[trigger] lpt::weight_ok(jobs,m,i),
        forall|i:int| 0<=i<jobs.len() ==> #[trigger] lpt::positive_weight(jobs,i)
    ensures forall|i:int| 0<=i<k ==> #[trigger] occupied(lpt::run(k,jobs,n),i)
    decreases n-k
{
    if n==k {
        lpt::lemma_first_positive_fill(k,jobs,m,n);
        assert forall|i:int| 0<=i<k implies #[trigger] occupied(lpt::run(k,jobs,n),i) by {
            assert(lpt::initial_distribution(lpt::run(k,jobs,n),n,i));
        }
    } else {
        let p=(n-1) as nat;
        lemma_occupied(k,jobs,m,p);
        lpt::lemma_run(k,jobs,m,p);
        let old=lpt::run(k,jobs,p);let next=lpt::run(k,jobs,n);
        lpt::lemma_min_index(old.0,k);
        let selected=lpt::min_index(old.0,k);
        assert forall|i:int| 0<=i<k implies #[trigger] occupied(next,i) by {
            assert(occupied(old,i));
            if i==selected { assert(next.1[i]==old.1[i].push(jobs[p as int])); }
            else { assert(next.1[i]==old.1[i]); }
        }
    }
}
pub open spec fn chosen_hot(xs:Seq<Classified>,l:int)->int {
    let s=split(xs,xs.len());
    budget(s.0.len() as int,s.1.len() as int,l,lpt::weight_sum(s.0,s.0.len()) as int,total_weight(xs,xs.len()) as int)
}
pub open spec fn hot_state(xs:Seq<Classified>,l:int)->lpt::State {
    let s=split(xs,xs.len());lpt::run(chosen_hot(xs,l) as nat,s.0,s.0.len())
}
pub open spec fn cold_state(xs:Seq<Classified>,l:int)->lpt::State {
    let s=split(xs,xs.len());lpt::run((l-chosen_hot(xs,l)) as nat,s.1,s.1.len())
}
pub proof fn lemma_class_assignment(xs:Seq<Classified>,l:int,m:nat)
    requires 2<=l<=xs.len(),split(xs,xs.len()).0.len()>0,split(xs,xs.len()).1.len()>0,
             forall|i:int| 0<=i<xs.len() ==> #[trigger] valid_weight(xs[i].0,m)
    ensures 1<=chosen_hot(xs,l)<=split(xs,xs.len()).0.len(),
            1<=l-chosen_hot(xs,l)<=split(xs,xs.len()).1.len(),
            hot_state(xs,l).1.len()+cold_state(xs,l).1.len()==l,
            hot_state(xs,l).2.len()+cold_state(xs,l).2.len()==xs.len(),
            lpt::state_ok(hot_state(xs,l),chosen_hot(xs,l) as nat),
            lpt::state_ok(cold_state(xs,l),(l-chosen_hot(xs,l)) as nat),
            lpt::spread(hot_state(xs,l).0,m),lpt::spread(cold_state(xs,l).0,m),
            forall|i:int| 0<=i<chosen_hot(xs,l) ==> #[trigger] occupied(hot_state(xs,l),i),
            forall|i:int| 0<=i<l-chosen_hot(xs,l) ==> #[trigger] occupied(cold_state(xs,l),i),
            forall|i:int| 0<=i<xs.len() ==> #[trigger] position_matches(xs,split(xs,xs.len()),i),
            forall|i:int| 0<=i<split(xs,xs.len()).0.len() ==> #[trigger] lpt::trace_match(hot_state(xs,l),split(xs,xs.len()).0,i),
            forall|i:int| 0<=i<split(xs,xs.len()).1.len() ==> #[trigger] lpt::trace_match(cold_state(xs,l),split(xs,xs.len()).1,i)
{
    lemma_split(xs,xs.len(),m);
    let s=split(xs,xs.len());
    lemma_class_weights(s.0,m);lemma_class_weights(s.1,m);
    lemma_budget(s.0.len() as int,s.1.len() as int,l,lpt::weight_sum(s.0,s.0.len()) as int,total_weight(xs,xs.len()) as int);
    let h=chosen_hot(xs,l) as nat;let c=(l-chosen_hot(xs,l)) as nat;
    lpt::lemma_run(h,s.0,m,s.0.len());lpt::lemma_run(c,s.1,m,s.1.len());
    lemma_occupied(h,s.0,m,s.0.len());lemma_occupied(c,s.1,m,s.1.len());
}
} // verus
