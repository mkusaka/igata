use vstd::prelude::*;
verus! {
pub type Part=(bool,Seq<int>); // class, exact fragment tokens
pub type State=(Seq<Part>,Seq<int>,Seq<int>); // emitted parts, pending cold, pending hot
pub type Event=(bool,Seq<int>,Seq<Seq<int>>,bool,bool,bool); // class, buffered, direct chunks, boundary, cold/hot flush

pub open spec fn count(s:Seq<int>,x:int)->nat
    decreases s.len()
{
    if s.len()==0 { 0 }
    else { count(s.drop_last(),x) + if s.last()==x {1nat} else {0nat} }
}
pub proof fn lemma_count_push(s:Seq<int>,y:int,x:int)
    ensures count(s.push(y),x)==count(s,x)+if y==x {1nat} else {0nat}
{
    assert(s.push(y).drop_last() =~= s);
}
pub proof fn lemma_count_append(a:Seq<int>,b:Seq<int>,x:int)
    ensures count(a+b,x)==count(a,x)+count(b,x)
    decreases b.len()
{
    if b.len()==0 { assert(a+b =~= a); }
    else {
        let p=b.drop_last();let y=b.last();
        lemma_count_append(a,p,x);
        lemma_count_push(p,y,x);lemma_count_push(a+p,y,x);
        assert(p.push(y) =~= b);
        assert((a+p).push(y) =~= a+b);
    }
}
pub open spec fn file_count(p:Seq<Part>,x:int)->nat
    decreases p.len()
{
    if p.len()==0 { 0 }
    else { file_count(p.drop_last(),x)+count(p.last().1,x) }
}
pub proof fn lemma_file_push(p:Seq<Part>,part:Part,x:int)
    ensures file_count(p.push(part),x)==file_count(p,x)+count(part.1,x)
{
    assert(p.push(part).drop_last() =~= p);
}
pub open spec fn direct_count(gs:Seq<Seq<int>>,n:nat,x:int)->nat
    decreases n
{
    if n==0 { 0 } else { direct_count(gs,(n-1) as nat,x)+count(gs[(n-1) as int],x) }
}
pub open spec fn nonempty_group(gs:Seq<Seq<int>>,i:int)->bool { gs[i].len()>0 }
pub open spec fn nonempty_file(p:Seq<Part>,i:int)->bool { p[i].1.len()>0 }
pub open spec fn all_files_nonempty(p:Seq<Part>)->bool {
    forall|i:int| 0<=i<p.len() ==> #[trigger] nonempty_file(p,i)
}
pub open spec fn direct_parts(p:Seq<Part>,gs:Seq<Seq<int>>,h:bool,n:nat)->Seq<Part>
    decreases n
{
    if n==0 { p }
    else { direct_parts(p,gs,h,(n-1) as nat).push((h,gs[(n-1) as int])) }
}
pub open spec fn direct_at(p:Seq<Part>,gs:Seq<Seq<int>>,h:bool,n:nat,i:int)->bool {
    direct_parts(p,gs,h,n)[p.len() as int+i]==(h,gs[i])
}
pub open spec fn old_at(p:Seq<Part>,next:Seq<Part>,i:int)->bool { p[i]==next[i] }
pub proof fn lemma_direct(p:Seq<Part>,gs:Seq<Seq<int>>,h:bool,n:nat,x:int)
    requires n<=gs.len(),all_files_nonempty(p),
        forall|i:int| 0<=i<gs.len() ==> #[trigger] nonempty_group(gs,i)
    ensures direct_parts(p,gs,h,n).len()==p.len()+n,
        file_count(direct_parts(p,gs,h,n),x)==file_count(p,x)+direct_count(gs,n,x),
        all_files_nonempty(direct_parts(p,gs,h,n)),
        forall|i:int| 0<=i<n ==> #[trigger] direct_at(p,gs,h,n,i),
        forall|i:int| 0<=i<p.len() ==> #[trigger] old_at(p,direct_parts(p,gs,h,n),i)
    decreases n
{
    if n==0 {
        assert forall|i:int| 0<=i<p.len() implies #[trigger] old_at(p,direct_parts(p,gs,h,n),i) by {}
    } else {
        let q=(n-1) as nat;lemma_direct(p,gs,h,q,x);
        let before=direct_parts(p,gs,h,q);let after=direct_parts(p,gs,h,n);
        let new=(h,gs[q as int]);lemma_file_push(before,new,x);
        assert(nonempty_group(gs,q as int));
        assert forall|i:int| 0<=i<after.len() implies #[trigger] nonempty_file(after,i) by {
            if i==before.len() as int { assert(after[i]==new); }
            else { assert(nonempty_file(before,i));assert(after[i]==before[i]); }
        }
        assert forall|i:int| 0<=i<n implies #[trigger] direct_at(p,gs,h,n,i) by {
            if i!=q as int {
                assert(direct_at(p,gs,h,q,i));
                assert(after[p.len() as int+i]==before[p.len() as int+i]);
            }
        }
        assert forall|i:int| 0<=i<p.len() implies #[trigger] old_at(p,after,i) by {
            assert(old_at(p,before,i));assert(after[i]==before[i]);
        }
    }
}
pub open spec fn state_count(s:State,x:int)->nat {
    file_count(s.0,x)+count(s.1,x)+count(s.2,x)
}
pub open spec fn event_count(e:Event,x:int)->nat {
    count(e.1,x)+direct_count(e.2,e.2.len(),x)
}
pub open spec fn valid_event(e:Event)->bool {
    (e.2.len()==0 || e.1.len()==0) &&
    (forall|i:int| 0<=i<e.2.len() ==> #[trigger] nonempty_group(e.2,i))
}
pub open spec fn body(s:State,e:Event)->State {
    if e.2.len()>0 { (direct_parts(s.0,e.2,e.0,e.2.len()),s.1,s.2) }
    else if e.0 { (s.0,s.1,s.2+e.1) } else { (s.0,s.1+e.1,s.2) }
}
pub proof fn lemma_body(s:State,e:Event,x:int)
    requires all_files_nonempty(s.0),valid_event(e)
    ensures all_files_nonempty(body(s,e).0),state_count(body(s,e),x)==state_count(s,x)+event_count(e,x)
{
    if e.2.len()>0 {
        lemma_direct(s.0,e.2,e.0,e.2.len(),x);
        assert(e.1.len()==0);
    } else if e.0 { lemma_count_append(s.2,e.1,x); }
    else { lemma_count_append(s.1,e.1,x); }
}
pub open spec fn cold_flush(s:State,flush:bool)->State {
    if flush && s.1.len()>0 { (s.0.push((false,s.1)),Seq::empty(),s.2) } else { s }
}
pub open spec fn hot_flush(s:State,flush:bool)->State {
    if flush && s.2.len()>0 { (s.0.push((true,s.2)),s.1,Seq::empty()) } else { s }
}
pub proof fn lemma_cold_flush(s:State,flush:bool,x:int)
    requires all_files_nonempty(s.0)
    ensures all_files_nonempty(cold_flush(s,flush).0),state_count(cold_flush(s,flush),x)==state_count(s,x),
        flush ==> cold_flush(s,flush).1.len()==0,cold_flush(s,flush).2==s.2
{
    if flush && s.1.len()>0 {
        let next=cold_flush(s,flush);
        lemma_file_push(s.0,(false,s.1),x);
        assert forall|i:int| 0<=i<next.0.len() implies #[trigger] nonempty_file(next.0,i) by {
            if i==s.0.len() as int { assert(next.0[i]==(false,s.1)); }
            else { assert(nonempty_file(s.0,i));assert(next.0[i]==s.0[i]); }
        }
    }
}
pub proof fn lemma_hot_flush(s:State,flush:bool,x:int)
    requires all_files_nonempty(s.0)
    ensures all_files_nonempty(hot_flush(s,flush).0),state_count(hot_flush(s,flush),x)==state_count(s,x),
        flush ==> hot_flush(s,flush).2.len()==0,hot_flush(s,flush).1==s.1
{
    if flush && s.2.len()>0 {
        let next=hot_flush(s,flush);
        lemma_file_push(s.0,(true,s.2),x);
        assert forall|i:int| 0<=i<next.0.len() implies #[trigger] nonempty_file(next.0,i) by {
            if i==s.0.len() as int { assert(next.0[i]==(true,s.2)); }
            else { assert(nonempty_file(s.0,i));assert(next.0[i]==s.0[i]); }
        }
    }
}
pub open spec fn step(s:State,e:Event)->State {
    hot_flush(cold_flush(body(s,e),e.3 || e.4),e.3 || e.5)
}
pub proof fn lemma_step(s:State,e:Event,x:int)
    requires all_files_nonempty(s.0),valid_event(e)
    ensures all_files_nonempty(step(s,e).0),state_count(step(s,e),x)==state_count(s,x)+event_count(e,x),
        e.3 ==> (step(s,e).1.len()==0 && step(s,e).2.len()==0)
{
    lemma_body(s,e,x);
    lemma_cold_flush(body(s,e),e.3 || e.4,x);
    lemma_hot_flush(cold_flush(body(s,e),e.3 || e.4),e.3 || e.5,x);
}
pub proof fn lemma_flush_order(s:State,e:Event)
    requires body(s,e).1.len()>0,body(s,e).2.len()>0,(e.3 || e.4),(e.3 || e.5)
    ensures step(s,e).0==body(s,e).0.push((false,body(s,e).1)).push((true,body(s,e).2))
{
}
pub open spec fn initial()->State { (Seq::empty(),Seq::empty(),Seq::empty()) }
pub open spec fn run(es:Seq<Event>,n:nat)->State
    decreases n
{
    if n==0 { initial() } else { step(run(es,(n-1) as nat),es[(n-1) as int]) }
}
pub open spec fn total_events(es:Seq<Event>,n:nat,x:int)->nat
    decreases n
{
    if n==0 { 0 } else { total_events(es,(n-1) as nat,x)+event_count(es[(n-1) as int],x) }
}
pub proof fn lemma_run(es:Seq<Event>,n:nat,x:int)
    requires n<=es.len(),forall|i:int| 0<=i<es.len() ==> #[trigger] valid_event(es[i])
    ensures all_files_nonempty(run(es,n).0),state_count(run(es,n),x)==total_events(es,n,x),
        n>0 && es[(n-1) as int].3 ==> (run(es,n).1.len()==0 && run(es,n).2.len()==0)
    decreases n
{
    if n>0 {
        let p=(n-1) as nat;
        lemma_run(es,p,x);
        assert(valid_event(es[p as int]));
        lemma_step(run(es,p),es[p as int],x);
    }
}
} // verus
