use vstd::prelude::*;
verus! {
pub type Frag=(int,nat);
pub type Part=(bool,Seq<Frag>);
pub type State=(Seq<Part>,Seq<Frag>,Seq<Frag>); // emitted buffered files, pending cold, pending hot
pub type Event=(bool,Option<Frag>,bool); // hot class, optional buffered fragment, boundary

pub open spec fn bytes(s:Seq<Frag>)->nat
    decreases s.len()
{
    if s.len()==0 { 0 } else { bytes(s.drop_last())+s.last().1 }
}
pub proof fn lemma_bytes_push(s:Seq<Frag>,x:Frag)
    ensures bytes(s.push(x))==bytes(s)+x.1
{
    assert(s.push(x).drop_last() =~= s);
}
pub open spec fn weight(e:Event)->nat {
    if e.1.is_some() { e.1.unwrap().1 } else { 0 }
}
pub open spec fn body(s:State,e:Event)->State {
    if e.1.is_none() { s }
    else if e.0 { (s.0,s.1,s.2.push(e.1.unwrap())) }
    else { (s.0,s.1.push(e.1.unwrap()),s.2) }
}
pub proof fn lemma_body_bound(s:State,e:Event,cap:nat)
    requires bytes(s.1)<=cap,bytes(s.2)<=cap
    ensures body(s,e).0==s.0,
        bytes(body(s,e).1)<=cap+weight(e),bytes(body(s,e).2)<=cap+weight(e)
{
    if e.1.is_some() {
        if e.0 { lemma_bytes_push(s.2,e.1.unwrap()); }
        else { lemma_bytes_push(s.1,e.1.unwrap()); }
    }
}
pub open spec fn needs_flush(s:Seq<Frag>,boundary:bool,cap:nat)->bool {
    s.len()>0 && (boundary || bytes(s)>cap)
}
pub proof fn lemma_threshold_equal(s:Seq<Frag>,cap:nat)
    requires bytes(s)==cap
    ensures !needs_flush(s,false,cap)
{
}
pub open spec fn nonempty_file(files:Seq<Part>,i:int)->bool { files[i].1.len()>0 }
pub open spec fn all_nonempty(files:Seq<Part>)->bool {
    forall|i:int| 0<=i<files.len() ==> #[trigger] nonempty_file(files,i)
}
pub open spec fn cold_flush(s:State,b:bool,c:nat)->State {
    if needs_flush(s.1,b,c) { (s.0.push((false,s.1)),Seq::empty(),s.2) } else { s }
}
pub open spec fn hot_flush(s:State,b:bool,c:nat)->State {
    if needs_flush(s.2,b,c) { (s.0.push((true,s.2)),s.1,Seq::empty()) } else { s }
}
pub proof fn lemma_cold(s:State,b:bool,c:nat)
    requires all_nonempty(s.0)
    ensures all_nonempty(cold_flush(s,b,c).0),bytes(cold_flush(s,b,c).1)<=c,
        b ==> cold_flush(s,b,c).1.len()==0,
        cold_flush(s,b,c).2==s.2,
        if needs_flush(s.1,b,c) { cold_flush(s,b,c).0==s.0.push((false,s.1)) }
        else { cold_flush(s,b,c).0==s.0 && cold_flush(s,b,c).1==s.1 }
{
    if needs_flush(s.1,b,c) {
        let t=cold_flush(s,b,c);
        assert forall|i:int| 0<=i<t.0.len() implies #[trigger] nonempty_file(t.0,i) by {
            if i==s.0.len() as int { assert(t.0[i]==(false,s.1)); }
            else { assert(nonempty_file(s.0,i));assert(t.0[i]==s.0[i]); }
        }
    } else if s.1.len()==0 { assert(bytes(s.1)==0); }
}
pub proof fn lemma_hot(s:State,b:bool,c:nat)
    requires all_nonempty(s.0)
    ensures all_nonempty(hot_flush(s,b,c).0),bytes(hot_flush(s,b,c).2)<=c,
        b ==> hot_flush(s,b,c).2.len()==0,
        hot_flush(s,b,c).1==s.1,
        if needs_flush(s.2,b,c) { hot_flush(s,b,c).0==s.0.push((true,s.2)) }
        else { hot_flush(s,b,c).0==s.0 && hot_flush(s,b,c).2==s.2 }
{
    if needs_flush(s.2,b,c) {
        let t=hot_flush(s,b,c);
        assert forall|i:int| 0<=i<t.0.len() implies #[trigger] nonempty_file(t.0,i) by {
            if i==s.0.len() as int { assert(t.0[i]==(true,s.2)); }
            else { assert(nonempty_file(s.0,i));assert(t.0[i]==s.0[i]); }
        }
    } else if s.2.len()==0 { assert(bytes(s.2)==0); }
}
pub open spec fn step(s:State,e:Event,c:nat)->State {
    hot_flush(cold_flush(body(s,e),e.2,c),e.2,c)
}
pub open spec fn bounded_part(s:State,i:int,cap:nat)->bool { bytes(s.0[i].1)<=cap }
pub open spec fn same_old_part(a:State,b:State,i:int)->bool { a.0[i]==b.0[i] }
pub proof fn lemma_step(s:State,e:Event,c:nat)
    requires all_nonempty(s.0),bytes(s.1)<=c,bytes(s.2)<=c
    ensures all_nonempty(step(s,e,c).0),bytes(step(s,e,c).1)<=c,bytes(step(s,e,c).2)<=c,
        e.2 ==> (step(s,e,c).1.len()==0 && step(s,e,c).2.len()==0),
        s.0.len()<=step(s,e,c).0.len()<=s.0.len()+2,
        forall|i:int| s.0.len()<=i<step(s,e,c).0.len() ==> #[trigger] bounded_part(step(s,e,c),i,c+weight(e)),
        forall|i:int| 0<=i<s.0.len() ==> #[trigger] same_old_part(s,step(s,e,c),i)
{
    lemma_body_bound(s,e,c);
    let a=body(s,e);let d=cold_flush(a,e.2,c);let t=step(s,e,c);
    lemma_cold(a,e.2,c);lemma_hot(d,e.2,c);
    assert forall|i:int| s.0.len()<=i<t.0.len() implies #[trigger] bounded_part(t,i,c+weight(e)) by {
        if i>=d.0.len() as int {
            assert(needs_flush(d.2,e.2,c));assert(i==d.0.len() as int);
            assert(t.0[i]==(true,d.2));assert(d.2==a.2);
        } else {
            assert(needs_flush(a.1,e.2,c));assert(i==s.0.len() as int);
            assert(d.0[i]==(false,a.1));assert(t.0[i]==d.0[i]);
        }
    }
    assert forall|i:int| 0<=i<s.0.len() implies #[trigger] same_old_part(s,t,i) by {
        assert(d.0[i]==s.0[i]);assert(t.0[i]==d.0[i]);
    }
}
pub proof fn lemma_two_flush_order(s:State,e:Event,c:nat)
    requires needs_flush(body(s,e).1,e.2,c),needs_flush(body(s,e).2,e.2,c)
    ensures step(s,e,c).0==s.0.push((false,body(s,e).1)).push((true,body(s,e).2))
{
}
pub open spec fn initial()->State { (Seq::empty(),Seq::empty(),Seq::empty()) }
pub open spec fn run(events:Seq<Event>,c:nat,n:nat)->State
    decreases n
{
    if n==0 { initial() }
    else { step(run(events,c,(n-1) as nat),events[(n-1) as int],c) }
}
pub proof fn lemma_run(events:Seq<Event>,c:nat,n:nat)
    requires n<=events.len()
    ensures all_nonempty(run(events,c,n).0),bytes(run(events,c,n).1)<=c,bytes(run(events,c,n).2)<=c,
        n>0 && events[(n-1) as int].2 ==> (run(events,c,n).1.len()==0 && run(events,c,n).2.len()==0)
    decreases n
{
    if n>0 {
        let p=(n-1) as nat;
        lemma_run(events,c,p);
        lemma_step(run(events,c,p),events[p as int],c);
    }
}
} // verus
