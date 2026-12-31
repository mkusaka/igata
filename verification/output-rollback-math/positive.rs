use vstd::prelude::*;
verus! {
pub type Files=Seq<Option<int>>; // abstract exact content token or absent
pub type Change=(int,int,Option<int>); // destination ordinal, new token, exact backup or absent
pub type Rollback=(Files,bool); // final abstract state, keep-stage/error flag

pub open spec fn row_ok(old:Files,c:Change)->bool {
    0<=c.0<old.len() && c.2==old[c.0]
}
pub open spec fn unique_pair(ch:Seq<Change>,i:int,j:int)->bool {
    i==j || ch[i].0!=ch[j].0
}
pub open spec fn valid(old:Files,ch:Seq<Change>)->bool {
    (forall|i:int| 0<=i<ch.len() ==> #[trigger] row_ok(old,ch[i])) &&
    (forall|i:int,j:int| 0<=i<ch.len() && 0<=j<ch.len() ==> #[trigger] unique_pair(ch,i,j))
}
pub open spec fn untouched(ch:Seq<Change>,i:int,d:int)->bool {
    ch[i].0!=d
}
pub open spec fn publish_prefix(old:Files,ch:Seq<Change>,n:nat)->Files
    decreases n
{
    if n==0 { old }
    else {
        let c=ch[(n-1) as int];
        publish_prefix(old,ch,(n-1) as nat).update(c.0,Some(c.1))
    }
}
pub proof fn lemma_published_length(old:Files,ch:Seq<Change>,n:nat)
    requires valid(old,ch), n<=ch.len()
    ensures publish_prefix(old,ch,n).len()==old.len()
    decreases n
{
    if n>0 {
        lemma_published_length(old,ch,(n-1) as nat);
        assert(row_ok(old,ch[(n-1) as int]));
    }
}
pub proof fn lemma_untouched(old:Files,ch:Seq<Change>,n:nat,d:int)
    requires valid(old,ch),n<=ch.len(),0<=d<old.len(),
             forall|i:int| 0<=i<n ==> #[trigger] untouched(ch,i,d)
    ensures publish_prefix(old,ch,n)[d]==old[d]
    decreases n
{
    if n>0 {
        let p=(n-1) as nat;
        lemma_untouched(old,ch,p,d);
        lemma_published_length(old,ch,p);
        assert(untouched(ch,p as int,d));
        assert(row_ok(old,ch[p as int]));
    }
}
pub proof fn lemma_published_target(old:Files,ch:Seq<Change>,n:nat,j:int)
    requires valid(old,ch),0<=j<n<=ch.len()
    ensures publish_prefix(old,ch,n)[ch[j].0]==Some(ch[j].1)
    decreases n
{
    let p=(n-1) as nat;
    lemma_published_length(old,ch,p);
    assert(row_ok(old,ch[j]));
    assert(row_ok(old,ch[p as int]));
    if j!=p as int {
        lemma_published_target(old,ch,p,j);
        assert(unique_pair(ch,j,p as int));
    }
}
pub open spec fn rollback_all(state:Files,ch:Seq<Change>,n:nat)->Files
    decreases n
{
    if n==0 { state }
    else {
        let c=ch[(n-1) as int];
        rollback_all(state.update(c.0,c.2),ch,(n-1) as nat)
    }
}
pub proof fn lemma_one_inverse(old:Files,ch:Seq<Change>,n:nat)
    requires valid(old,ch),0<n<=ch.len()
    ensures publish_prefix(old,ch,n).update(ch[(n-1) as int].0,ch[(n-1) as int].2)
            ==publish_prefix(old,ch,(n-1) as nat)
{
    let p=(n-1) as nat;
    let c=ch[p as int];
    assert(row_ok(old,c));
    assert forall|i:int| 0<=i<p implies #[trigger] untouched(ch,i,c.0) by {
        assert(unique_pair(ch,i,p as int));
    }
    lemma_untouched(old,ch,p,c.0);
    lemma_published_length(old,ch,p);
    let previous=publish_prefix(old,ch,p);
    let changed=publish_prefix(old,ch,n).update(c.0,c.2);
    assert(previous[c.0]==c.2);
    assert(changed.len()==previous.len());
    assert forall|i:int| 0<=i<previous.len() implies #[trigger] changed[i]==#[trigger] previous[i] by {
        if i==c.0 { assert(changed[i]==c.2); }
        else { assert(changed[i]==previous[i]); }
    }
    assert(changed =~= previous);
}
pub proof fn lemma_full_rollback(old:Files,ch:Seq<Change>,n:nat)
    requires valid(old,ch),n<=ch.len()
    ensures rollback_all(publish_prefix(old,ch,n),ch,n)==old
    decreases n
{
    if n>0 {
        lemma_one_inverse(old,ch,n);
        lemma_full_rollback(old,ch,(n-1) as nat);
    }
}
pub open spec fn rollback_attempt(state:Files,ch:Seq<Change>,ok:Seq<bool>,n:nat)->Rollback
    decreases n
{
    if n==0 { (state,false) }
    else {
        let p=(n-1) as nat;
        let c=ch[p as int];
        let passed=ok[p as int];
        let next=if passed { state.update(c.0,c.2) } else { state };
        let r=rollback_attempt(next,ch,ok,p);
        (r.0, !passed || r.1)
    }
}
pub open spec fn all_ok(ok:Seq<bool>,n:nat)->bool {
    forall|i:int| 0<=i<n ==> #[trigger] ok[i]
}
pub proof fn lemma_rollback_status(state:Files,ch:Seq<Change>,ok:Seq<bool>,n:nat)
    requires n<=ch.len(),n<=ok.len()
    ensures !rollback_attempt(state,ch,ok,n).1 <==> all_ok(ok,n),
            all_ok(ok,n) ==> rollback_attempt(state,ch,ok,n).0==rollback_all(state,ch,n)
    decreases n
{
    if n>0 {
        let p=(n-1) as nat;
        let c=ch[p as int];
        let passed=ok[p as int];
        let next=if passed { state.update(c.0,c.2) } else { state };
        lemma_rollback_status(next,ch,ok,p);
        if all_ok(ok,n) {
            assert(ok[p as int]);
            assert forall|i:int| 0<=i<p implies #[trigger] ok[i] by { }
            assert(all_ok(ok,p));
        }
        if ok[p as int] && all_ok(ok,p) {
            assert forall|i:int| 0<=i<n implies #[trigger] ok[i] by {
                if i==p as int { assert(ok[i]); }
                else { assert(0<=i<p); }
            }
            assert(all_ok(ok,n));
        }
    }
}
pub proof fn lemma_successful_reverse_restore(old:Files,ch:Seq<Change>,ok:Seq<bool>,n:nat)
    requires valid(old,ch),n<=ch.len(),n<=ok.len(),all_ok(ok,n)
    ensures rollback_attempt(publish_prefix(old,ch,n),ch,ok,n)==(old,false)
{
    lemma_rollback_status(publish_prefix(old,ch,n),ch,ok,n);
    lemma_full_rollback(old,ch,n);
}
pub proof fn lemma_failed_rollback_keeps_stage(state:Files,ch:Seq<Change>,ok:Seq<bool>,n:nat,i:int)
    requires n<=ch.len(),n<=ok.len(),0<=i<n,!ok[i]
    ensures rollback_attempt(state,ch,ok,n).1
{
    lemma_rollback_status(state,ch,ok,n);
    if all_ok(ok,n) { assert(ok[i]); }
}
pub open spec fn witness_old()->Files { seq![None::<int>,Some(1int)] }
pub open spec fn witness_changes()->Seq<Change> { seq![(0int,9int,None::<int>),(1int,8int,Some(1int))] }
pub proof fn lemma_nonvacuous()
    ensures valid(witness_old(),witness_changes()),
            publish_prefix(witness_old(),witness_changes(),2)==seq![Some(9int),Some(8int)],
            rollback_attempt(publish_prefix(witness_old(),witness_changes(),2),witness_changes(),seq![true,true],2)==(witness_old(),false)
{
    let old=witness_old();let ch=witness_changes();
    assert forall|i:int| 0<=i<ch.len() implies #[trigger] row_ok(old,ch[i]) by {
        if i==0 { assert(ch[i].0==0); }
        else { assert(i==1); assert(ch[i].0==1); }
    }
    assert forall|i:int,j:int| 0<=i<ch.len()&&0<=j<ch.len() implies #[trigger] unique_pair(ch,i,j) by {
        if i!=j {
            if i==0 { assert(j==1); }
            else { assert(i==1); assert(j==0); }
        }
    }
    assert(valid(old,ch));
    lemma_published_target(old,ch,2,0);
    lemma_published_target(old,ch,2,1);
    lemma_published_length(old,ch,2);
    assert(publish_prefix(old,ch,2) =~= seq![Some(9int),Some(8int)]);
    let ok=seq![true,true];
    assert forall|i:int| 0<=i<2 implies #[trigger] ok[i] by { if i!=0 { assert(i==1); } }
    assert(all_ok(ok,2));
    lemma_successful_reverse_restore(old,ch,ok,2);
}
} // verus
