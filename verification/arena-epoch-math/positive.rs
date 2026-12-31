use vstd::prelude::*;
verus! {
pub type Node=(Seq<u8>,Option<int>,Seq<u8>,Option<int>,Seq<u8>);
pub type Handle=(nat,int);
pub type State=(nat,Seq<Node>,Seq<Handle>,Seq<Handle>); // epoch, immutable arena, pending roots, transient leases
pub open spec fn prior(c:Option<int>,i:int)->bool {
    match c { None=>true,Some(j)=>0<=j<i }
}
pub open spec fn node_valid(n:Node,i:int)->bool { prior(n.1,i) && prior(n.3,i) }
pub open spec fn render(nodes:Seq<Node>,i:int)->Seq<u8>
    decreases if i>=0 { i as nat+1 } else {0nat}
{
    if i<0 || i>=nodes.len() {Seq::empty()}
    else {
        let n=nodes[i];
        let a=match n.1 {Some(j)=>if 0<=j<i {render(nodes,j)} else {Seq::empty()},None=>Seq::empty()};
        let b=match n.3 {Some(j)=>if 0<=j<i {render(nodes,j)} else {Seq::empty()},None=>Seq::empty()};
        n.0+a+n.2+b+n.4
    }
}
pub open spec fn handle_valid(s:State,h:Handle)->bool {h.0==s.0 && 0<=h.1<s.1.len()}
pub open spec fn valid(s:State)->bool {
    (forall|i:int| 0<=i<s.1.len() ==> #[trigger] node_valid(s.1[i],i)) &&
    (forall|i:int| 0<=i<s.2.len() ==> #[trigger] handle_valid(s,s.2[i])) &&
    (forall|i:int| 0<=i<s.3.len() ==> #[trigger] handle_valid(s,s.3[i]))
}
pub open spec fn alloc(s:State,n:Node)->State {
    (s.0,s.1.push(n),s.2,s.3.push((s.0,s.1.len() as int)))
}
pub open spec fn take_pending(s:State)->State {
    (s.0,s.1,s.2.drop_last(),s.3.push(s.2.last()))
}
pub open spec fn flush_pending(s:State)->State {(s.0,s.1,Seq::empty(),s.3)}
pub open spec fn release_at(s:State,i:int)->State {
    (s.0,s.1,s.2,s.3.subrange(0,i)+s.3.subrange(i+1,s.3.len() as int))
}
pub open spec fn publish_at(s:State,i:int)->State {
    (s.0,s.1,s.2.push(s.3[i]),release_at(s,i).3)
}
pub open spec fn can_reset(s:State)->bool {s.2.len()==0 && s.3.len()==0}
pub open spec fn reset(s:State)->State {
    if can_reset(s) {(s.0+1,Seq::empty(),Seq::empty(),Seq::empty())} else {s}
}
pub proof fn lemma_render_append(a:Seq<Node>,n:Node,i:int)
    requires 0<=i<a.len(),
        forall|j:int| 0<=j<a.len() ==> #[trigger] node_valid(a[j],j)
    ensures render(a.push(n),i)==render(a,i)
    decreases i as nat
{
    let b=a.push(n);
    assert(b[i]==a[i]);assert(node_valid(a[i],i));
    if let Some(j)=a[i].1 {assert(0<=j<i);lemma_render_append(a,n,j);}
    if let Some(j)=a[i].3 {assert(0<=j<i);lemma_render_append(a,n,j);}
}
pub proof fn lemma_alloc(s:State,n:Node)
    requires valid(s),node_valid(n,s.1.len() as int)
    ensures valid(alloc(s,n)),
        handle_valid(alloc(s,n),(s.0,s.1.len() as int)),
        alloc(s,n).3.last()==(s.0,s.1.len() as int),
        forall|i:int| 0<=i<s.1.len() ==> #[trigger] render(alloc(s,n).1,i)==render(s.1,i)
{
    let t=alloc(s,n);
    assert forall|i:int|0<=i<t.1.len() implies #[trigger] node_valid(t.1[i],i) by {
        if i==s.1.len() as int {assert(t.1[i]==n);}
        else {assert(node_valid(s.1[i],i));assert(t.1[i]==s.1[i]);}
    }
    assert forall|i:int|0<=i<t.2.len() implies #[trigger] handle_valid(t,t.2[i]) by {
        assert(handle_valid(s,s.2[i]));
    }
    assert forall|i:int|0<=i<t.3.len() implies #[trigger] handle_valid(t,t.3[i]) by {
        if i==s.3.len() as int {assert(t.3[i]==(s.0,s.1.len() as int));}
        else {assert(handle_valid(s,s.3[i]));assert(t.3[i]==s.3[i]);}
    }
    assert forall|i:int|0<=i<s.1.len() implies #[trigger] render(t.1,i)==render(s.1,i) by {
        lemma_render_append(s.1,n,i);
    }
}
pub proof fn lemma_take(s:State)
    requires valid(s),s.2.len()>0
    ensures valid(take_pending(s)),take_pending(s).3.last()==s.2.last(),
        take_pending(s).2.len()+1==s.2.len(),take_pending(s).3.len()==s.3.len()+1,
        take_pending(s).0==s.0,take_pending(s).1==s.1
{
    let t=take_pending(s);let h=s.2.last();let k=s.2.len() as int-1;assert(h==s.2[k]);assert(handle_valid(s,s.2[k]));
    assert forall|i:int|0<=i<t.2.len() implies #[trigger] handle_valid(t,t.2[i]) by {
        assert(t.2[i]==s.2[i]);assert(handle_valid(s,s.2[i]));
    }
    assert forall|i:int|0<=i<t.3.len() implies #[trigger] handle_valid(t,t.3[i]) by {
        if i==s.3.len() as int {assert(t.3[i]==h);}
        else {assert(t.3[i]==s.3[i]);assert(handle_valid(s,s.3[i]));}
    }
}
pub proof fn lemma_flush_keeps_leases(s:State)
    requires valid(s)
    ensures valid(flush_pending(s)),flush_pending(s).3==s.3,
        flush_pending(s).0==s.0,flush_pending(s).1==s.1,
        flush_pending(s).2.len()==0,
        s.3.len()>0 ==> !can_reset(flush_pending(s))
{
    let t=flush_pending(s);
    assert forall|i:int|0<=i<t.3.len() implies #[trigger] handle_valid(t,t.3[i]) by {
        assert(handle_valid(s,s.3[i]));
    }
}
pub proof fn lemma_release(s:State,i:int)
    requires valid(s),0<=i<s.3.len()
    ensures valid(release_at(s,i)),release_at(s,i).3.len()+1==s.3.len(),
        release_at(s,i).0==s.0 && release_at(s,i).1==s.1 && release_at(s,i).2==s.2,
        forall|k:int|0<=k<release_at(s,i).3.len() ==> #[trigger] release_at(s,i).3[k]==s.3[if k<i {k} else {k+1}]
{
    let t=release_at(s,i);
    assert forall|k:int|0<=k<t.1.len() implies #[trigger] node_valid(t.1[k],k) by {
        assert(node_valid(s.1[k],k));
    }
    assert forall|k:int|0<=k<t.2.len() implies #[trigger] handle_valid(t,t.2[k]) by {
        assert(t.2[k]==s.2[k]);assert(handle_valid(s,s.2[k]));
    }
    assert forall|k:int|0<=k<t.3.len() implies #[trigger] t.3[k]==s.3[if k<i {k} else {k+1}] by {
        if k<i {assert(t.3[k]==s.3.subrange(0,i)[k]);}
        else {assert(t.3[k]==s.3.subrange(i+1,s.3.len() as int)[k-i]);}
    }
    assert forall|k:int|0<=k<t.3.len() implies #[trigger] handle_valid(t,t.3[k]) by {
        let old=if k<i {k} else {k+1};
        assert(0<=old<s.3.len());assert(handle_valid(s,s.3[old]));
    }
    assert(valid(t));
}
pub proof fn lemma_publish(s:State,i:int)
    requires valid(s),0<=i<s.3.len()
    ensures valid(publish_at(s,i)),publish_at(s,i).2.last()==s.3[i],
        publish_at(s,i).2.len()==s.2.len()+1 && publish_at(s,i).3.len()+1==s.3.len(),
        publish_at(s,i).0==s.0 && publish_at(s,i).1==s.1,
        !can_reset(publish_at(s,i))
{
    lemma_release(s,i);
    let t=publish_at(s,i);
    assert(handle_valid(s,s.3[i]));
    assert forall|k:int|0<=k<t.2.len() implies #[trigger] handle_valid(t,t.2[k]) by {
        if k==s.2.len() as int {assert(t.2[k]==s.3[i]);}
        else {assert(t.2[k]==s.2[k]);assert(handle_valid(s,s.2[k]));}
    }
    assert forall|k:int|0<=k<t.3.len() implies #[trigger] handle_valid(t,t.3[k]) by {
        assert(t.3[k]==release_at(s,i).3[k]);
        assert(handle_valid(release_at(s,i),release_at(s,i).3[k]));
    }
}
pub proof fn lemma_reset(s:State)
    requires valid(s),can_reset(s)
    ensures valid(reset(s)),reset(s).0==s.0+1,reset(s).1.len()==0,
        forall|h:Handle| h.0==s.0 ==> !(#[trigger] handle_valid(reset(s),h))
{
}
pub proof fn lemma_stale_after_reallocation(s:State,h:Handle,n:Node)
    requires valid(s),can_reset(s),h.0==s.0,node_valid(n,0)
    ensures valid(alloc(reset(s),n)),!handle_valid(alloc(reset(s),n),h)
{
    lemma_reset(s);
    lemma_alloc(reset(s),n);
}
pub open spec fn leaf(b:u8)->Node {(seq![b],None,Seq::empty(),None,Seq::empty())}
pub open spec fn example()->State {(3nat,seq![leaf(7)],seq![(3nat,0int)],Seq::empty())}
pub proof fn lemma_local_taken_root_survives()
    ensures take_pending(example()).3==seq![(3nat,0int)],
        !can_reset(flush_pending(take_pending(example()))),
        handle_valid(flush_pending(take_pending(example())),(3nat,0int)),
        render(flush_pending(take_pending(example())).1,0)==seq![7u8],
        can_reset(release_at(flush_pending(take_pending(example())),0)),
        !handle_valid(alloc(reset(release_at(flush_pending(take_pending(example())),0)),leaf(9)),(3nat,0int))
{
    let a=example();let t=take_pending(a);let f=flush_pending(t);
    assert(t.3 =~= seq![(3nat,0int)]);
    assert(f.1==a.1);assert(render(f.1,0) =~= seq![7u8]);
    let c=release_at(f,0);assert(c.3 =~= Seq::<Handle>::empty());
}
} // verus
