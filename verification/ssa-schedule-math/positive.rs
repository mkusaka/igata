use vstd::prelude::*;
#[path="wb.rs"] pub mod wb;
use wb::ssa;
verus! {
pub open spec fn schedule(s:ssa::Ssa,n:nat)->Seq<int>
    decreases n
{
    if n==0 { Seq::empty() }
    else {
        let p=(n-1) as nat;
        if s.2[p as int] { schedule(s,p).push(p as int) } else { schedule(s,p) }
    }
}
pub open spec fn touched_count(s:ssa::Ssa,n:nat)->nat
    decreases n
{
    if n==0 { 0 }
    else { touched_count(s,(n-1) as nat) + if s.2[(n-1) as int] {1nat} else {0nat} }
}
pub open spec fn ascending_pair(q:Seq<int>,i:int,j:int)->bool { q[i]<q[j] }
pub open spec fn ascending(q:Seq<int>)->bool {
    forall|i:int,j:int| 0<=i<j<q.len() ==> #[trigger] ascending_pair(q,i,j)
}
pub open spec fn membership(s:ssa::Ssa,q:Seq<int>,n:nat,i:int)->bool {
    wb::written(q,q.len(),i)==(0<=i<n && s.2[i])
}
pub proof fn lemma_written_prefix_push(q:Seq<int>,x:int,k:nat,i:int)
    requires k<=q.len()
    ensures wb::written(q.push(x),k,i)==wb::written(q,k,i)
    decreases k
{
    if k>0 {
        lemma_written_prefix_push(q,x,(k-1) as nat,i);
        assert(q.push(x)[(k-1) as int]==q[(k-1) as int]);
    }
}
pub proof fn lemma_written_push(q:Seq<int>,x:int,i:int)
    ensures wb::written(q.push(x),q.len()+1,i)==(wb::written(q,q.len(),i) || i==x)
{
    lemma_written_prefix_push(q,x,q.len(),i);
    assert(q.push(x)[q.len() as int]==x);
}
pub proof fn lemma_schedule(s:ssa::Ssa,n:nat)
    requires n<=s.2.len()
    ensures schedule(s,n).len()==touched_count(s,n),
        ascending(schedule(s,n)),wb::valid_schedule(s,schedule(s,n),n),
        forall|i:int| #[trigger] membership(s,schedule(s,n),n,i)
    decreases n
{
    if n==0 {
        assert forall|i:int| #[trigger] membership(s,schedule(s,n),n,i) by {}
    } else {
        let p=(n-1) as nat;lemma_schedule(s,p);
        let old=schedule(s,p);let new=schedule(s,n);
        assert forall|i:int| 0<=i<new.len() implies #[trigger] wb::allowed_slot(s,new,i,n) by {
            if s.2[p as int] && i==old.len() as int { assert(new[i]==p as int); }
            else {
                assert(0<=i<old.len());assert(wb::allowed_slot(s,old,i,p));assert(new[i]==old[i]);
            }
        }
        assert forall|i:int,j:int| 0<=i<j<new.len() implies #[trigger] ascending_pair(new,i,j) by {
            if s.2[p as int] && j==old.len() as int {
                assert(wb::allowed_slot(s,old,i,p));assert(new[j]==p as int && new[i]==old[i]);
            } else {
                assert(ascending_pair(old,i,j));assert(new[i]==old[i] && new[j]==old[j]);
            }
        }
        assert forall|i:int,j:int| 0<=i<j<new.len() implies #[trigger] wb::distinct_slot(new,i,j) by {
            assert(ascending_pair(new,i,j));
        }
        assert forall|i:int| #[trigger] membership(s,new,n,i) by {
            assert(membership(s,old,p,i));
            if s.2[p as int] { lemma_written_push(old,p as int,i); }
        }
    }
}
pub proof fn lemma_complete_schedule(s:ssa::Ssa)
    ensures wb::valid_schedule(s,schedule(s,s.2.len()),s.2.len()),
        wb::complete_coverage(s,schedule(s,s.2.len()),s.2.len())
{
    let n=s.2.len();let q=schedule(s,n);
    lemma_schedule(s,n);
    assert forall|i:int| 0<=i<n implies #[trigger] wb::coverage_at(s,q,i) by {
        assert(membership(s,q,n,i));
    }
}
pub proof fn lemma_constructed_writeback(frame:Seq<u64>,ops:Seq<ssa::Instruction>,ctx:ssa::Context)
    requires ops.len()<=16,
        forall|i:int| 0<=i<ops.len() ==> #[trigger] ssa::valid_instruction(ops[i],frame.len())
    ensures {
        let s=ssa::versioned(frame,ops,ops.len());
        let q=schedule(s,s.2.len());
        (wb::flush(frame,s,q,q.len()),ctx)==(ssa::sequential(frame,ops,ops.len()),ctx)
    },
{
    ssa::lemma_run(frame,ops,ops.len());
    let s=ssa::versioned(frame,ops,ops.len());let q=schedule(s,s.2.len());
    lemma_complete_schedule(s);
    wb::lemma_region_writeback(frame,ops,q,ctx);
}
pub open spec fn sample()->ssa::Ssa {
    (seq![1u64,2u64,3u64],seq![0int,1int,2int],seq![true,false,true])
}
pub proof fn lemma_concrete_schedule()
    ensures schedule(sample(),3)==seq![0int,2int],
        touched_count(sample(),3)==2
{
    reveal_with_fuel(schedule,4);reveal_with_fuel(touched_count,4);
    assert(schedule(sample(),3) =~= seq![0int,2int]);
}
} // verus
