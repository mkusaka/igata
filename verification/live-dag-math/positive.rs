use vstd::prelude::*;
verus! {
// 0 input, 1 literal, 2 copy, 3 low32 wrapping add, 4 full64 wrapping add.
pub type Def=(nat,int,int,u64);
pub open spec fn valid_def(o:Def,i:int,inputs:nat)->bool {
    if o.0==0 { 0<=o.1<inputs }
    else if o.0==1 { true }
    else if o.0==2 { 0<=o.1<i }
    else { (o.0==3 || o.0==4) && 0<=o.1<i && 0<=o.2<i }
}
pub open spec fn closed_at(ops:Seq<Def>,live:Set<int>,i:int)->bool {
    let o=ops[i];
    !live.contains(i) || (o.0<=1 || (live.contains(o.1) && (o.0==2 || live.contains(o.2))))
}
pub open spec fn add32(a:u64,b:u64)->u64 {
    ((a as int+b as int)%4294967296) as u64
}
pub open spec fn add64(a:u64,b:u64)->u64 {
    ((a as int+b as int)%18446744073709551616) as u64
}
pub open spec fn raw_value(o:Def,input:Seq<u64>,prev:Seq<u64>)->u64 {
    if o.0==0 { input[o.1] }
    else if o.0==1 { o.3 }
    else if o.0==2 { prev[o.1] }
    else if o.0==3 { add32(prev[o.1],prev[o.2]) }
    else { add64(prev[o.1],prev[o.2]) }
}
pub open spec fn present_or_zero(v:Option<u64>)->u64 { match v { Some(x)=>x, None=>0u64 } }
pub open spec fn live_value(o:Def,input:Seq<u64>,prev:Seq<Option<u64>>)->u64 {
    if o.0==0 { input[o.1] }
    else if o.0==1 { o.3 }
    else if o.0==2 { present_or_zero(prev[o.1]) }
    else if o.0==3 { add32(present_or_zero(prev[o.1]),present_or_zero(prev[o.2])) }
    else { add64(present_or_zero(prev[o.1]),present_or_zero(prev[o.2])) }
}
pub open spec fn full(input:Seq<u64>,ops:Seq<Def>,n:nat)->Seq<u64>
    decreases n
{
    if n==0 { Seq::empty() }
    else { let i=(n-1) as nat; let p=full(input,ops,i); p.push(raw_value(ops[i as int],input,p)) }
}
pub open spec fn sparse(input:Seq<u64>,ops:Seq<Def>,live:Set<int>,n:nat)->Seq<Option<u64>>
    decreases n
{
    if n==0 { Seq::empty() }
    else {
        let i=(n-1) as nat;let p=sparse(input,ops,live,i);
        p.push(if live.contains(i as int) {Some(live_value(ops[i as int],input,p))} else {None})
    }
}
pub open spec fn same_at(a:Seq<u64>,b:Seq<Option<u64>>,live:Set<int>,j:int)->bool {
    b[j]==if live.contains(j) {Some(a[j])} else {None}
}
pub proof fn lemma_live_prefix(input:Seq<u64>,ops:Seq<Def>,live:Set<int>,n:nat)
    requires n<=ops.len(),
        forall|i:int| 0<=i<ops.len() ==> #[trigger] valid_def(ops[i],i,input.len()),
        forall|i:int| 0<=i<ops.len() ==> #[trigger] closed_at(ops,live,i),
    ensures full(input,ops,n).len()==n,sparse(input,ops,live,n).len()==n,
        forall|j:int| 0<=j<n ==> #[trigger] same_at(full(input,ops,n),sparse(input,ops,live,n),live,j)
    decreases n
{
    if n>0 {
        let i=(n-1) as nat;lemma_live_prefix(input,ops,live,i);
        let p=full(input,ops,i);let q=sparse(input,ops,live,i);
        let o=ops[i as int];assert(valid_def(o,i as int,input.len()));assert(closed_at(ops,live,i as int));
        if live.contains(i as int) {
            if o.0>=2 {
                assert(0<=o.1<i);assert(live.contains(o.1));assert(same_at(p,q,live,o.1));
                assert(q[o.1]==Some(p[o.1]));
                if o.0>=3 {
                    assert(0<=o.2<i);assert(live.contains(o.2));assert(same_at(p,q,live,o.2));
                    assert(q[o.2]==Some(p[o.2]));
                }
            }
            assert(raw_value(o,input,p)==live_value(o,input,q));
        }
        let a=full(input,ops,n);let b=sparse(input,ops,live,n);
        assert forall|j:int| 0<=j<n implies #[trigger] same_at(a,b,live,j) by {
            if j<i {
                assert(a[j]==p[j] && b[j]==q[j]);assert(same_at(p,q,live,j));
            } else { assert(j==i as int); }
        }
    }
}
pub open spec fn root_valid(roots:Seq<Option<int>>,live:Set<int>,n:nat,slot:int)->bool {
    match roots[slot] { None=>true, Some(v)=>0<=v<n && live.contains(v) }
}
pub open spec fn full_frame(input:Seq<u64>,values:Seq<u64>,roots:Seq<Option<int>>)->Seq<u64> {
    Seq::new(input.len(),|i:int| match roots[i] {None=>input[i],Some(v)=>values[v]})
}
pub open spec fn live_frame(input:Seq<u64>,values:Seq<Option<u64>>,roots:Seq<Option<int>>)->Seq<u64> {
    Seq::new(input.len(),|i:int| match roots[i] {None=>input[i],Some(v)=>present_or_zero(values[v])})
}
pub proof fn lemma_root_materialize(input:Seq<u64>,ops:Seq<Def>,live:Set<int>,roots:Seq<Option<int>>)
    requires roots.len()==input.len(),
        forall|i:int| 0<=i<ops.len() ==> #[trigger] valid_def(ops[i],i,input.len()),
        forall|i:int| 0<=i<ops.len() ==> #[trigger] closed_at(ops,live,i),
        forall|j:int| 0<=j<roots.len() ==> #[trigger] root_valid(roots,live,ops.len(),j),
    ensures full_frame(input,full(input,ops,ops.len()),roots)
        ==live_frame(input,sparse(input,ops,live,ops.len()),roots)
{
    lemma_live_prefix(input,ops,live,ops.len());
    let a=full(input,ops,ops.len());let b=sparse(input,ops,live,ops.len());
    let x=full_frame(input,a,roots);let y=live_frame(input,b,roots);
    assert forall|i:int| 0<=i<input.len() implies #[trigger] x[i]==y[i] by {
        assert(root_valid(roots,live,ops.len(),i));
        if let Some(v)=roots[i] {
            assert(same_at(a,b,live,v));assert(b[v]==Some(a[v]));
        }
    }
    assert(x =~= y);
}
pub open spec fn concrete_defs()->Seq<Def> {
    seq![(0nat,0int,0int,0u64),(0nat,1int,0int,0u64),
        (3nat,0int,1int,0u64),(1nat,0int,0int,99u64),
        (2nat,2int,0int,0u64)]
}
pub proof fn lemma_concrete_highbit_and_dead()
    ensures full(seq![4294967296u64,1u64],concrete_defs(),5)==seq![4294967296u64,1u64,1u64,99u64,1u64],
        sparse(seq![4294967296u64,1u64],concrete_defs(),set![0int,1int,2int,4int],5)
        ==seq![Some(4294967296u64),Some(1u64),Some(1u64),None,Some(1u64)]
{
    reveal_with_fuel(full,6);reveal_with_fuel(sparse,6);
    assert(full(seq![4294967296u64,1u64],concrete_defs(),5) =~= seq![4294967296u64,1u64,1u64,99u64,1u64]);
    assert(sparse(seq![4294967296u64,1u64],concrete_defs(),set![0int,1int,2int,4int],5)
        =~= seq![Some(4294967296u64),Some(1u64),Some(1u64),None,Some(1u64)]);
}
} // verus
