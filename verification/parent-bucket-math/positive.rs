use vstd::prelude::*;
#[path="parent.rs"] mod parent;
#[path="filter.rs"] mod filter;
#[path="worklist.rs"] mod worklist;
verus! {
pub type Function=(int,int); // existing order, function id and root type index
pub type Event=(int,int); // signature id and function id

pub open spec fn function_ok(par:Seq<Option<int>>,f:Function)->bool {
    parent::node_ok(par,Some(f.1))
}
pub open spec fn functions_ok(par:Seq<Option<int>>,fs:Seq<Function>)->bool {
    forall|i:int| 0<=i<fs.len() ==> #[trigger] function_ok(par,fs[i])
}
pub open spec fn signature_ok(sig:Seq<int>,n:nat,i:int)->bool { 0<=sig[i]<n }
pub open spec fn valid_sigs(sig:Seq<int>,n:nat)->bool {
    forall|i:int| 0<=i<sig.len() ==> #[trigger] signature_ok(sig,n,i)
}
pub proof fn lemma_walk_valid_signatures(par:Seq<Option<int>>,c:Seq<int>,r:Seq<nat>,k:nat,node:Option<int>,b:nat)
    requires parent::shape(par,c,r,k),parent::node_ok(par,node)
    ensures valid_sigs(parent::walk(par,c,node,b).0,k)
    decreases b
{
    if b>0 && node.is_some() {
        let i=node.unwrap();
        assert(parent::edge_ok(par,c,r,k,i));
        let next=par[i];
        assert(parent::node_ok(par,next));
        lemma_walk_valid_signatures(par,c,r,k,next,(b-1) as nat);
        let tail=parent::walk(par,c,next,(b-1) as nat).0;
        let s=parent::walk(par,c,node,b).0;
        assert forall|j:int| 0<=j<s.len() implies #[trigger] signature_ok(s,k,j) by {
            if j==0 { assert(s[j]==c[i]); }
            else {
                assert(0<=j-1<tail.len());
                assert(signature_ok(tail,k,j-1));
                assert(s[j]==tail[j-1]);
            }
        }
    }
}
pub open spec fn reference_function(par:Seq<Option<int>>,c:Seq<int>,f:Function)->Seq<Event> {
    parent::event_trace(parent::walk(par,c,Some(f.1),par.len()).0,f.0)
}
pub open spec fn accumulator_function(par:Seq<Option<int>>,c:Seq<int>,f:Function,b:nat)->Seq<Event> {
    parent::event_trace(parent::walk_acc(par,c,Some(f.1),b,Seq::<int>::empty()).0,f.0)
}
pub proof fn lemma_function_events(par:Seq<Option<int>>,c:Seq<int>,r:Seq<nat>,k:nat,f:Function,b:nat)
    requires parent::shape(par,c,r,k),function_ok(par,f),b>=par.len()
    ensures reference_function(par,c,f)==accumulator_function(par,c,f,b),
            filter::valid_events(k,reference_function(par,c,f))
{
    parent::lemma_canonical_trace_equal(par,c,r,k,Some(f.1),b,f.0);
    lemma_walk_valid_signatures(par,c,r,k,Some(f.1),par.len());
    let s=parent::walk(par,c,Some(f.1),par.len()).0;
    parent::lemma_event_order(s,f.0);
    let e=reference_function(par,c,f);
    assert forall|j:int| 0<=j<e.len() implies #[trigger] filter::event_valid(k,e[j]) by {
        assert(signature_ok(s,k,j));
        assert(e[j]==(s[j],f.0));
    }
}
pub proof fn lemma_events_concat(k:nat,a:Seq<Event>,b:Seq<Event>)
    requires filter::valid_events(k,a),filter::valid_events(k,b)
    ensures filter::valid_events(k,a+b)
{
    assert forall|i:int| 0<=i<(a+b).len() implies #[trigger] filter::event_valid(k,(a+b)[i]) by {
        if i<a.len(){ assert((a+b)[i]==a[i]); assert(filter::event_valid(k,a[i])); }
        else { assert((a+b)[i]==b[i-a.len() as int]); assert(filter::event_valid(k,b[i-a.len() as int])); }
    }
}
pub open spec fn reference_events(par:Seq<Option<int>>,c:Seq<int>,fs:Seq<Function>,n:nat)->Seq<Event>
    decreases n
{
    if n==0 { Seq::empty() }
    else { reference_events(par,c,fs,(n-1) as nat)+reference_function(par,c,fs[(n-1) as int]) }
}
pub open spec fn accumulator_events(par:Seq<Option<int>>,c:Seq<int>,fs:Seq<Function>,b:nat,n:nat)->Seq<Event>
    decreases n
{
    if n==0 { Seq::empty() }
    else { accumulator_events(par,c,fs,b,(n-1) as nat)+accumulator_function(par,c,fs[(n-1) as int],b) }
}
pub proof fn lemma_event_stream(par:Seq<Option<int>>,c:Seq<int>,r:Seq<nat>,k:nat,fs:Seq<Function>,b:nat,n:nat)
    requires parent::shape(par,c,r,k),functions_ok(par,fs),n<=fs.len(),b>=par.len()
    ensures reference_events(par,c,fs,n)==accumulator_events(par,c,fs,b,n),
            filter::valid_events(k,reference_events(par,c,fs,n))
    decreases n
{
    if n>0 {
        let p=(n-1) as nat;
        lemma_event_stream(par,c,r,k,fs,b,p);
        assert(function_ok(par,fs[p as int]));
        lemma_function_events(par,c,r,k,fs[p as int],b);
        lemma_events_concat(k,reference_events(par,c,fs,p),reference_function(par,c,fs[p as int]));
    }
}
pub open spec fn reference_base(par:Seq<Option<int>>,c:Seq<int>,k:nat,fs:Seq<Function>)->Seq<Seq<int>> {
    let ev=reference_events(par,c,fs,fs.len());
    filter::eager_prefix(k,ev,ev.len())
}
pub open spec fn lazy_base(par:Seq<Option<int>>,c:Seq<int>,k:nat,fs:Seq<Function>,b:nat)->Seq<Seq<int>> {
    let ev=accumulator_events(par,c,fs,b,fs.len());
    Seq::new(k,|i:int| filter::stable_filter_prefix(ev,i,ev.len()))
}
pub proof fn lemma_base_equal(par:Seq<Option<int>>,c:Seq<int>,r:Seq<nat>,k:nat,fs:Seq<Function>,b:nat)
    requires parent::shape(par,c,r,k),functions_ok(par,fs),b>=par.len()
    ensures reference_base(par,c,k,fs)==lazy_base(par,c,k,fs,b),reference_base(par,c,k,fs).len()==k
{
    lemma_event_stream(par,c,r,k,fs,b,fs.len());
    let ev=reference_events(par,c,fs,fs.len());
    filter::lemma_all_prefixes(k,ev,ev.len());
    let a=reference_base(par,c,k,fs);
    let l=lazy_base(par,c,k,fs,b);
    assert(a.len()==k && l.len()==k);
    assert forall|i:int| 0<=i<k implies #[trigger] a[i]==#[trigger] l[i] by {
        assert(filter::matches_projection(a,ev,ev.len(),i));
    }
    assert(a =~= l);
}
pub open spec fn actions_ok(k:nat,acts:Seq<worklist::Action>)->bool {
    forall|i:int| 0<=i<acts.len() ==> #[trigger] action_valid(k,acts[i])
}
pub open spec fn action_valid(k:nat,a:worklist::Action)->bool {
    a.0==0 || (a.0==1 && 0<=a.1<k) || a.0==2
}
pub open spec fn eager_init(base:Seq<Seq<int>>,p:Seq<int>)->worklist::Eager {
    (p,base,Seq::<worklist::Event>::empty())
}
pub open spec fn lazy_init(k:nat,p:Seq<int>)->worklist::Lazy {
    (p,Seq::new(k,|i:int| false),Seq::<worklist::Event>::empty())
}
pub proof fn lemma_composed_observer(par:Seq<Option<int>>,c:Seq<int>,r:Seq<nat>,k:nat,fs:Seq<Function>,b:nat,p:Seq<int>,acts:Seq<worklist::Action>)
    requires parent::shape(par,c,r,k),functions_ok(par,fs),b>=par.len(),actions_ok(k,acts)
    ensures worklist::eager_run(eager_init(reference_base(par,c,k,fs),p),acts,acts.len()).2
            ==worklist::lazy_run(lazy_base(par,c,k,fs,b),lazy_init(k,p),acts,acts.len()).2
{
    lemma_base_equal(par,c,r,k,fs,b);
    let base=lazy_base(par,c,k,fs,b);
    assert(base.len()==k);
    worklist::lemma_initial(base,p);
    assert forall|i:int| 0<=i<acts.len() implies #[trigger] worklist::action_ok(base,acts[i]) by {
        assert(action_valid(k,acts[i]));
    }
    worklist::lemma_run(base,eager_init(reference_base(par,c,k,fs),p),lazy_init(k,p),acts,acts.len());
}
pub open spec fn witness_functions()->Seq<Function> { seq![(9int,2int),(7int,1int)] }
pub open spec fn witness_actions()->Seq<worklist::Action> {
    seq![(1int,0int),(2int,0int),(1int,0int),(2int,0int),(2int,0int),(2int,0int),(2int,0int)]
}
pub proof fn lemma_composed_witness()
    ensures reference_base(parent::wp(),parent::wc(),3,witness_functions()).len()==3,
            reference_base(parent::wp(),parent::wc(),3,witness_functions())[0]==seq![9int,9int,7int,7int],
            lazy_base(parent::wp(),parent::wc(),3,witness_functions(),3)[0]==seq![9int,9int,7int,7int],
            worklist::eager_run(eager_init(reference_base(parent::wp(),parent::wc(),3,witness_functions()),Seq::<int>::empty()),witness_actions(),7).2
            ==seq![Some(7int),Some(7int),Some(9int),Some(9int),None::<int>],
            worklist::lazy_run(lazy_base(parent::wp(),parent::wc(),3,witness_functions(),3),lazy_init(3,Seq::<int>::empty()),witness_actions(),7).2
            ==seq![Some(7int),Some(7int),Some(9int),Some(9int),None::<int>]
{
    let par=parent::wp();let c=parent::wc();let rank=parent::wr();let fs=witness_functions();
    parent::lemma_nonvacuous_duplicate();
    let tail=parent::walk(par,c,Some(1int),3);
    reveal_with_fuel(parent::walk,4);
    assert(tail.0 =~= seq![0int,0int]);
    parent::lemma_event_order(tail.0,7);
    assert(reference_function(par,c,(7int,1int)) =~= seq![(0int,7int),(0int,7int)]);
    assert(reference_function(par,c,(9int,2int)) =~= seq![(2int,9int),(0int,9int),(0int,9int)]);
    reveal_with_fuel(reference_events,3);
    let ev=reference_events(par,c,fs,2);
    assert(ev =~= seq![(2int,9int),(0int,9int),(0int,9int),(0int,7int),(0int,7int)]);
    assert forall|i:int| 0<=i<fs.len() implies #[trigger] function_ok(par,fs[i]) by {
        if i==0 { assert(fs[i].1==2); }else{ assert(i==1); assert(fs[i].1==1); }
    }
    assert(functions_ok(par,fs));
    lemma_base_equal(par,c,rank,3,fs,3);
    let base=reference_base(par,c,3,fs);
    lemma_event_stream(par,c,rank,3,fs,3,2);
    filter::lemma_all_prefixes(3,ev,ev.len());
    assert(filter::matches_projection(base,ev,ev.len(),0));
    reveal_with_fuel(filter::stable_filter_prefix,6);
    assert(base[0] =~= seq![9int,9int,7int,7int]);
    let acts=witness_actions();
    assert forall|i:int| 0<=i<acts.len() implies #[trigger] action_valid(3,acts[i]) by {
        if i==0 || i==2 { assert(acts[i]==(1int,0int)); }
        else { assert(acts[i]==(2int,0int)); }
    }
    assert(actions_ok(3,acts));
    lemma_composed_observer(par,c,rank,3,fs,3,Seq::empty(),acts);
    reveal_with_fuel(worklist::eager_run,8);
    assert(worklist::eager_run(eager_init(base,Seq::empty()),acts,7).2 =~= seq![Some(7int),Some(7int),Some(9int),Some(9int),None::<int>]);
}
pub open spec fn parent_for_test()->Seq<Option<int>> { parent::wp() }
pub open spec fn canon_for_test()->Seq<int> { parent::wc() }
pub open spec fn witness_trace()->Seq<worklist::Event> {
    worklist::eager_run(eager_init(reference_base(parent::wp(),parent::wc(),3,witness_functions()),Seq::<int>::empty()),witness_actions(),7).2
}
} // verus
