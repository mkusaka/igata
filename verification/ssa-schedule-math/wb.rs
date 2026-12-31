use vstd::prelude::*;
#[path="ssa.rs"] pub mod ssa;
verus! {
pub open spec fn allowed_slot(s:ssa::Ssa,order:Seq<int>,i:int,n:nat)->bool {
    0<=order[i]<n && s.2[order[i]]
}
pub open spec fn distinct_slot(order:Seq<int>,i:int,j:int)->bool { order[i]!=order[j] }
pub open spec fn valid_schedule(s:ssa::Ssa,order:Seq<int>,n:nat)->bool {
    (forall|i:int| 0<=i<order.len() ==> #[trigger] allowed_slot(s,order,i,n)) &&
    (forall|i:int,j:int| 0<=i<j<order.len() ==> #[trigger] distinct_slot(order,i,j))
}
pub open spec fn written(order:Seq<int>,k:nat,i:int)->bool
    decreases k
{
    if k==0 { false } else { written(order,(k-1) as nat,i) || order[(k-1) as int]==i }
}
pub open spec fn coverage_at(s:ssa::Ssa,order:Seq<int>,i:int)->bool {
    written(order,order.len(),i)==s.2[i]
}
pub open spec fn complete_coverage(s:ssa::Ssa,order:Seq<int>,n:nat)->bool {
    forall|i:int| 0<=i<n ==> #[trigger] coverage_at(s,order,i)
}
pub open spec fn flush(frame:Seq<u64>,s:ssa::Ssa,order:Seq<int>,k:nat)->Seq<u64>
    decreases k
{
    if k==0 { frame }
    else {
        let p=(k-1) as nat;let j=order[p as int];
        flush(frame,s,order,p).update(j,ssa::read(s,j))
    }
}
pub open spec fn prefix_value(frame:Seq<u64>,s:ssa::Ssa,order:Seq<int>,k:nat,i:int)->bool {
    flush(frame,s,order,k)[i]==if written(order,k,i) { ssa::read(s,i) } else { frame[i] }
}
pub proof fn lemma_flush_prefix(frame:Seq<u64>,s:ssa::Ssa,order:Seq<int>,k:nat,final_frame:Seq<u64>)
    requires frame.len()==final_frame.len(),ssa::state_ok(s,final_frame),
        valid_schedule(s,order,frame.len()),k<=order.len()
    ensures flush(frame,s,order,k).len()==frame.len(),
        forall|i:int| 0<=i<frame.len() ==> #[trigger] prefix_value(frame,s,order,k,i)
    decreases k
{
    if k==0 {
        assert forall|i:int| 0<=i<frame.len() implies #[trigger] prefix_value(frame,s,order,k,i) by {}
    } else {
        let p=(k-1) as nat;let j=order[p as int];
        lemma_flush_prefix(frame,s,order,p,final_frame);
        assert(allowed_slot(s,order,p as int,frame.len()));
        assert(ssa::same_read(s,final_frame,j));
        assert forall|i:int| 0<=i<frame.len() implies #[trigger] prefix_value(frame,s,order,k,i) by {
            if i==j { assert(flush(frame,s,order,k)[i]==ssa::read(s,i)); }
            else {
                assert(prefix_value(frame,s,order,p,i));
                assert(flush(frame,s,order,k)[i]==flush(frame,s,order,p)[i]);
            }
        }
    }
}
pub proof fn lemma_flush_complete(frame:Seq<u64>,s:ssa::Ssa,order:Seq<int>,final_frame:Seq<u64>)
    requires frame.len()==final_frame.len(),ssa::state_ok(s,final_frame),
        valid_schedule(s,order,frame.len()),complete_coverage(s,order,frame.len())
    ensures flush(frame,s,order,order.len())==ssa::materialize(frame,s)
{
    lemma_flush_prefix(frame,s,order,order.len(),final_frame);
    let result=flush(frame,s,order,order.len());let all=ssa::materialize(frame,s);
    assert(result =~= all) by {
        assert forall|i:int| 0<=i<frame.len() implies #[trigger] result[i]==all[i] by {
            assert(prefix_value(frame,s,order,order.len(),i));assert(coverage_at(s,order,i));
        }
    }
}
pub proof fn lemma_order_independent(frame:Seq<u64>,s:ssa::Ssa,a:Seq<int>,b:Seq<int>,final_frame:Seq<u64>)
    requires frame.len()==final_frame.len(),ssa::state_ok(s,final_frame),
        valid_schedule(s,a,frame.len()),complete_coverage(s,a,frame.len()),
        valid_schedule(s,b,frame.len()),complete_coverage(s,b,frame.len())
    ensures flush(frame,s,a,a.len())==flush(frame,s,b,b.len())
{
    lemma_flush_complete(frame,s,a,final_frame);lemma_flush_complete(frame,s,b,final_frame);
}
pub proof fn lemma_region_writeback(frame:Seq<u64>,ops:Seq<ssa::Instruction>,order:Seq<int>,ctx:ssa::Context)
    requires ops.len()<=16,
        forall|i:int| 0<=i<ops.len() ==> #[trigger] ssa::valid_instruction(ops[i],frame.len()),
        valid_schedule(ssa::versioned(frame,ops,ops.len()),order,frame.len()),
        complete_coverage(ssa::versioned(frame,ops,ops.len()),order,frame.len())
    ensures (flush(frame,ssa::versioned(frame,ops,ops.len()),order,order.len()),ctx)==(ssa::sequential(frame,ops,ops.len()),ctx)
{
    lemma_region_writeback_internal(frame,ops,order,ctx);
}
pub proof fn lemma_region_writeback_internal(frame:Seq<u64>,ops:Seq<ssa::Instruction>,order:Seq<int>,ctx:ssa::Context)
    requires ops.len()<=16,
        forall|i:int| 0<=i<ops.len() ==> #[trigger] ssa::valid_instruction(ops[i],frame.len()),
        valid_schedule(ssa::versioned(frame,ops,ops.len()),order,frame.len()),
        complete_coverage(ssa::versioned(frame,ops,ops.len()),order,frame.len())
    ensures flush(frame,ssa::versioned(frame,ops,ops.len()),order,order.len())==ssa::sequential(frame,ops,ops.len())
{
    ssa::lemma_run(frame,ops,ops.len());ssa::lemma_finalize(frame,ops,ctx);
    lemma_flush_complete(frame,ssa::versioned(frame,ops,ops.len()),order,ssa::sequential(frame,ops,ops.len()));
}
pub open spec fn witness()->ssa::Ssa { ssa::versioned(ssa::example_frame(),ssa::example_ops(),ssa::example_ops().len()) }
pub proof fn lemma_witness()
    ensures flush(ssa::example_frame(),witness(),seq![2int,0int,1int],1)==seq![10u64,20u64,10u64],
        flush(ssa::example_frame(),witness(),seq![0int,2int,1int],3)==seq![99u64,99u64,10u64],
        flush(ssa::example_frame(),witness(),seq![0int,1int],2)==seq![99u64,99u64,0u64]
{
    reveal_with_fuel(ssa::versioned,4);reveal_with_fuel(flush,4);
    assert(flush(ssa::example_frame(),witness(),seq![2int,0int,1int],1) =~= seq![10u64,20u64,10u64]);
    assert(flush(ssa::example_frame(),witness(),seq![0int,2int,1int],3) =~= seq![99u64,99u64,10u64]);
    assert(flush(ssa::example_frame(),witness(),seq![0int,1int],2) =~= seq![99u64,99u64,0u64]);
}
} // verus
