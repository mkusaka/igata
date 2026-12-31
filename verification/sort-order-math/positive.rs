use vstd::prelude::*;
verus! {
pub type Job=(int,nat); // ordinal and exact source-length weight
pub open spec fn precedes(a:Job,b:Job)->bool {
    a.1>b.1 || (a.1==b.1 && a.0<b.0)
}
pub proof fn lemma_order_irreflexive(a:Job)
    ensures !precedes(a,a)
{
}
pub proof fn lemma_order_transitive(a:Job,b:Job,c:Job)
    requires precedes(a,b),precedes(b,c)
    ensures precedes(a,c)
{
}
pub proof fn lemma_order_total(a:Job,b:Job)
    requires a!=b
    ensures precedes(a,b) || precedes(b,a), !(precedes(a,b) && precedes(b,a))
{
}
pub open spec fn ordered_pair(s:Seq<Job>,i:int,j:int)->bool {
    precedes(s[i],s[j])
}
pub open spec fn sorted(s:Seq<Job>)->bool {
    forall|i:int,j:int| 0<=i<j<s.len() ==> #[trigger] ordered_pair(s,i,j)
}
pub open spec fn valid_job(x:Job,weights:Seq<nat>)->bool {
    0<=x.0<weights.len() && x.1==weights[x.0]
}
pub open spec fn valid_jobs(s:Seq<Job>,weights:Seq<nat>)->bool {
    forall|i:int| 0<=i<s.len() ==> #[trigger] valid_job(s[i],weights)
}
pub open spec fn distinct_ordinals(s:Seq<Job>,i:int,j:int)->bool { s[i].0!=s[j].0 }
pub proof fn lemma_sorted_valid_distinct(s:Seq<Job>,weights:Seq<nat>)
    requires sorted(s),valid_jobs(s,weights)
    ensures forall|i:int,j:int| 0<=i<j<s.len() ==> #[trigger] distinct_ordinals(s,i,j)
{
    assert forall|i:int,j:int| 0<=i<j<s.len() implies #[trigger] distinct_ordinals(s,i,j) by {
        assert(ordered_pair(s,i,j));
        assert(valid_job(s[i],weights) && valid_job(s[j],weights));
        if s[i].0==s[j].0 {
            assert(s[i]==s[j]);
            lemma_order_irreflexive(s[i]);
        }
    }
}
pub open spec fn member(s:Seq<Job>,x:Job)->bool {
    exists|i:int| 0<=i<s.len() && s[i]==x
}
pub open spec fn same_members(a:Seq<Job>,b:Seq<Job>)->bool {
    forall|x:Job| #[trigger] member(a,x) == #[trigger] member(b,x)
}
pub proof fn lemma_member(s:Seq<Job>,i:int)
    requires 0<=i<s.len()
    ensures member(s,s[i])
{
    assert(exists|j:int| 0<=j<s.len() && s[j]==s[i]) by { assert(s[i]==s[i]); }
}
pub open spec fn same_at(a:Seq<Job>,b:Seq<Job>,i:int)->bool { a[i]==b[i] }
pub proof fn lemma_same_prefix(a:Seq<Job>,b:Seq<Job>,n:nat)
    requires a.len()==b.len(),n<=a.len(),sorted(a),sorted(b),same_members(a,b)
    ensures forall|i:int| 0<=i<n ==> #[trigger] same_at(a,b,i)
    decreases n
{
    if n>0 {
        let p=(n-1) as nat;let i=p as int;
        lemma_same_prefix(a,b,p);
        lemma_member(a,i);lemma_member(b,i);
        assert(member(b,a[i]));
        assert(member(a,b[i]));
        let j=choose|j:int| 0<=j<b.len() && b[j]==a[i];
        let k=choose|k:int| 0<=k<a.len() && a[k]==b[i];
        if j<i {
            assert(same_at(a,b,j));
            assert(a[j]==a[i]);
            assert(ordered_pair(a,j,i));
            lemma_order_irreflexive(a[i]);
        } else if k<i {
            assert(same_at(a,b,k));
            assert(b[k]==b[i]);
            assert(ordered_pair(b,k,i));
            lemma_order_irreflexive(b[i]);
        } else if j>i && k>i {
            assert(ordered_pair(b,i,j));
            assert(ordered_pair(a,i,k));
            lemma_order_transitive(a[i],b[i],a[i]);
            lemma_order_irreflexive(a[i]);
        }
        assert(a[i]==b[i]);
        assert forall|q:int| 0<=q<n implies #[trigger] same_at(a,b,q) by {
            if q<i { assert(same_at(a,b,q)); }
        }
    }
}
pub proof fn lemma_unique_sorted_permutation(a:Seq<Job>,b:Seq<Job>,weights:Seq<nat>)
    requires a.len()==b.len(),sorted(a),sorted(b),same_members(a,b),valid_jobs(a,weights),valid_jobs(b,weights)
    ensures a==b,
        forall|i:int,j:int| 0<=i<j<a.len() ==> #[trigger] distinct_ordinals(a,i,j),
        forall|i:int,j:int| 0<=i<j<b.len() ==> #[trigger] distinct_ordinals(b,i,j)
{
    lemma_same_prefix(a,b,a.len());
    assert(a =~= b) by {
        assert forall|i:int| 0<=i<a.len() implies #[trigger] a[i]==b[i] by { assert(same_at(a,b,i)); }
    }
    lemma_sorted_valid_distinct(a,weights);
    lemma_sorted_valid_distinct(b,weights);
}
} // verus
