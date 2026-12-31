use vstd::prelude::*;
verus! {
pub type Job=(int,nat); // identity token and nonnegative weight
pub type Assignment=(Job,int);
pub type State=(Seq<nat>,Seq<Seq<Job>>,Seq<Assignment>); // loads, groups, ordered assignment trace

pub open spec fn lexle(l:Seq<nat>,i:int,j:int)->bool {
    l[i]<l[j] || (l[i]==l[j] && i<=j)
}
pub proof fn lemma_lex_trans(l:Seq<nat>,i:int,j:int,k:int)
    requires lexle(l,i,j),lexle(l,j,k)
    ensures lexle(l,i,k)
{
}
pub open spec fn min_index(l:Seq<nat>,n:nat)->int
    decreases n
{
    if n<=1 { 0 }
    else {
        let prior=min_index(l,(n-1) as nat);
        if l[(n-1) as int]<l[prior] { (n-1) as int } else { prior }
    }
}
pub proof fn lemma_min_index(l:Seq<nat>,n:nat)
    requires 0<n<=l.len()
    ensures 0<=min_index(l,n)<n, forall|j:int| 0<=j<n ==> #[trigger] lexle(l,min_index(l,n),j)
    decreases n
{
    if n>1 {
        let p=(n-1) as nat;
        lemma_min_index(l,p);
        let before=min_index(l,p);let after=min_index(l,n);
        assert(lexle(l,after,before));
        assert forall|j:int| 0<=j<n implies #[trigger] lexle(l,after,j) by {
            if j==p as int { assert(lexle(l,after,j)); }
            else {
                assert(lexle(l,before,j));
                lemma_lex_trans(l,after,before,j);
            }
        }
    }
}
pub proof fn lemma_min_unique(l:Seq<nat>,n:nat,i:int,k:int)
    requires 0<n<=l.len(),0<=i<n,0<=k<n,
             forall|j:int| 0<=j<n ==> #[trigger] lexle(l,i,j),
             forall|j:int| 0<=j<n ==> #[trigger] lexle(l,k,j)
    ensures i==k
{
    assert(lexle(l,i,k) && lexle(l,k,i));
}
pub open spec fn spread(l:Seq<nat>,m:nat)->bool {
    forall|i:int,j:int| 0<=i<l.len() && 0<=j<l.len() ==> #[trigger] between(l,i,j,m)
}
pub open spec fn between(l:Seq<nat>,i:int,j:int,m:nat)->bool { l[i]<=l[j]+m }
pub open spec fn assign_load(l:Seq<nat>,w:nat)->Seq<nat> {
    let k=min_index(l,l.len());l.update(k,l[k]+w)
}
pub proof fn lemma_spread(l:Seq<nat>,w:nat,m:nat)
    requires l.len()>0,spread(l,m),w<=m
    ensures spread(assign_load(l,w),m)
{
    lemma_min_index(l,l.len());
    let k=min_index(l,l.len());
    let next=assign_load(l,w);
    assert(next.len()==l.len());
    assert forall|i:int,j:int| 0<=i<next.len() && 0<=j<next.len() implies #[trigger] between(next,i,j,m) by {
        if i==k && j!=k {
            assert(lexle(l,k,j));assert(l[k]<=l[j]);
            assert(next[i]==l[k]+w && next[j]==l[j]);
        } else if i!=k && j==k {
            assert(between(l,i,j,m));
            assert(next[i]==l[i] && next[j]==l[k]+w);
        } else if i!=k && j!=k {
            assert(between(l,i,j,m));assert(next[i]==l[i] && next[j]==l[j]);
        }
    }
}
pub open spec fn weight_sum(s:Seq<Job>,n:nat)->nat
    decreases n
{
    if n==0 { 0 } else { weight_sum(s,(n-1) as nat)+s[(n-1) as int].1 }
}
pub proof fn lemma_sum_append(s:Seq<Job>,x:Job,n:nat)
    requires n<=s.len()
    ensures weight_sum(s.push(x),n)==weight_sum(s,n)
    decreases n
{
    if n>0 {
        lemma_sum_append(s,x,(n-1) as nat);
        assert(s.push(x)[(n-1) as int]==s[(n-1) as int]);
    }
}
pub open spec fn projection(t:Seq<Assignment>,i:int,n:nat)->Seq<Job>
    decreases n
{
    if n==0 { Seq::empty() }
    else if t[(n-1) as int].1==i { projection(t,i,(n-1) as nat).push(t[(n-1) as int].0) }
    else { projection(t,i,(n-1) as nat) }
}
pub proof fn lemma_projection_append(t:Seq<Assignment>,x:Assignment,i:int,n:nat)
    requires n<=t.len()
    ensures projection(t.push(x),i,n)==projection(t,i,n)
    decreases n
{
    if n>0 {
        lemma_projection_append(t,x,i,(n-1) as nat);
        assert(t.push(x)[(n-1) as int]==t[(n-1) as int]);
    }
}
pub open spec fn group_ok(state:State,i:int)->bool {
    state.0[i]==weight_sum(state.1[i],state.1[i].len()) &&
    state.1[i]==projection(state.2,i,state.2.len())
}
pub open spec fn state_ok(state:State,k:nat)->bool {
    state.0.len()==k && state.1.len()==k &&
    (forall|i:int| 0<=i<k ==> #[trigger] group_ok(state,i)) &&
    (forall|j:int| 0<=j<state.2.len() ==> #[trigger] valid_assignment(state,k,j))
}
pub open spec fn valid_assignment(state:State,k:nat,j:int)->bool {0<=state.2[j].1<k}
pub open spec fn initial(k:nat)->State {
    (Seq::new(k,|i:int| 0nat),Seq::new(k,|i:int| Seq::<Job>::empty()),Seq::<Assignment>::empty())
}
pub proof fn lemma_initial(k:nat,m:nat)
    ensures state_ok(initial(k),k),spread(initial(k).0,m)
{
    let st=initial(k);
    assert forall|i:int| 0<=i<k implies #[trigger] group_ok(st,i) by {
        assert(st.0[i]==0 && st.1[i]==Seq::<Job>::empty());
    }
    assert forall|i:int,j:int| 0<=i<k && 0<=j<k implies #[trigger] between(st.0,i,j,m) by {
        assert(st.0[i]==0 && st.0[j]==0);
    }
}
pub open spec fn step(st:State,x:Job)->State {
    let k=min_index(st.0,st.0.len());
    (assign_load(st.0,x.1),st.1.update(k,st.1[k].push(x)),st.2.push((x,k)))
}
pub proof fn lemma_step(st:State,k:nat,x:Job,m:nat)
    requires k>0,state_ok(st,k),spread(st.0,m),x.1<=m
    ensures state_ok(step(st,x),k),spread(step(st,x).0,m),
            step(st,x).2==st.2.push((x,min_index(st.0,k)))
{
    lemma_min_index(st.0,k);lemma_spread(st.0,x.1,m);
    let selected=min_index(st.0,k);let next=step(st,x);
    assert(next.0.len()==k && next.1.len()==k);
    assert forall|i:int| 0<=i<k implies #[trigger] group_ok(next,i) by {
        assert(group_ok(st,i));
        lemma_projection_append(st.2,(x,selected),i,st.2.len());
        if i==selected {
            let prev=st.1[i];
            lemma_sum_append(prev,x,prev.len());
            assert(next.1[i]==prev.push(x));
            assert(weight_sum(next.1[i],next.1[i].len())==weight_sum(prev,prev.len())+x.1);
            assert(next.0[i]==st.0[i]+x.1);
            assert(projection(next.2,i,next.2.len())==projection(st.2,i,st.2.len()).push(x));
        } else {
            assert(next.0[i]==st.0[i] && next.1[i]==st.1[i]);
            assert(projection(next.2,i,next.2.len())==projection(st.2,i,st.2.len()));
        }
    }
    assert forall|j:int| 0<=j<next.2.len() implies #[trigger] valid_assignment(next,k,j) by {
        if j==st.2.len() as int { assert(next.2[j].1==selected); }
        else {
            assert(valid_assignment(st,k,j));
            assert(next.2[j]==st.2[j]);
        }
    }
}
pub open spec fn run(k:nat,jobs:Seq<Job>,n:nat)->State
    decreases n
{
    if n==0 { initial(k) }
    else { step(run(k,jobs,(n-1) as nat),jobs[(n-1) as int]) }
}
pub open spec fn weight_ok(jobs:Seq<Job>,m:nat,i:int)->bool { jobs[i].1<=m }
pub open spec fn trace_match(st:State,jobs:Seq<Job>,i:int)->bool { st.2[i].0==jobs[i] }
pub proof fn lemma_run(k:nat,jobs:Seq<Job>,m:nat,n:nat)
    requires k>0,n<=jobs.len(),forall|i:int| 0<=i<jobs.len() ==> #[trigger] weight_ok(jobs,m,i)
    ensures state_ok(run(k,jobs,n),k),spread(run(k,jobs,n).0,m),
            run(k,jobs,n).2.len()==n,
            forall|i:int| 0<=i<n ==> #[trigger] trace_match(run(k,jobs,n),jobs,i)
    decreases n
{
    if n==0 { lemma_initial(k,m); }
    else {
        let p=(n-1) as nat;lemma_run(k,jobs,m,p);
        assert(weight_ok(jobs,m,p as int));
        let st=run(k,jobs,p);let next=run(k,jobs,n);
        lemma_step(st,k,jobs[p as int],m);
        assert forall|i:int| 0<=i<n implies #[trigger] trace_match(next,jobs,i) by {
            if i==p as int { assert(next.2[i].0==jobs[i]); }
            else {
                assert(trace_match(st,jobs,i));assert(next.2[i]==st.2[i]);
            }
        }
    }
}
pub open spec fn positive_weight(jobs:Seq<Job>,i:int)->bool { jobs[i].1>0 }
pub open spec fn initial_distribution(st:State,n:nat,i:int)->bool {
    if i<n { st.0[i]>0 && st.1[i].len()>0 } else { st.0[i]==0 && st.1[i].len()==0 }
}
pub proof fn lemma_first_positive_fill(k:nat,jobs:Seq<Job>,m:nat,n:nat)
    requires k>0,n<=k,n<=jobs.len(),
             forall|i:int| 0<=i<jobs.len() ==> #[trigger] weight_ok(jobs,m,i),
             forall|i:int| 0<=i<jobs.len() ==> #[trigger] positive_weight(jobs,i)
    ensures forall|i:int| 0<=i<k ==> #[trigger] initial_distribution(run(k,jobs,n),n,i)
    decreases n
{
    if n==0 {
        assert forall|i:int| 0<=i<k implies #[trigger] initial_distribution(initial(k),n,i) by {
            assert(initial(k).0[i]==0 && initial(k).1[i]==Seq::<Job>::empty());
        }
    } else {
        let p=(n-1) as nat;
        lemma_first_positive_fill(k,jobs,m,p);lemma_run(k,jobs,m,p);
        let st=run(k,jobs,p);let next=run(k,jobs,n);
        let selected=min_index(st.0,k);
        lemma_min_index(st.0,k);
        assert(initial_distribution(st,p,p as int));
        assert(st.0[p as int]==0);
        assert(lexle(st.0,selected,p as int));
        if selected<p as int {
            assert(initial_distribution(st,p,selected));assert(st.0[selected]>0);
        } else if selected>p as int {
            assert(initial_distribution(st,p,selected));assert(st.0[selected]==0);
        }
        assert(selected==p as int);
        assert(positive_weight(jobs,p as int));
        assert forall|i:int| 0<=i<k implies #[trigger] initial_distribution(next,n,i) by {
            assert(initial_distribution(st,p,i));
            if i==selected { assert(next.0[i]>0 && next.1[i].len()>0); }
            else { assert(next.0[i]==st.0[i] && next.1[i]==st.1[i]); }
        }
    }
}
} // verus
