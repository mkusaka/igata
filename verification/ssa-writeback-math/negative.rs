use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_missing_final_scratch()
    ensures flush(ssa::example_frame(),witness(),seq![0int,1int],2)==seq![99u64,99u64,10u64]
{
    lemma_witness();
}
pub proof fn wrong_late_recompute_from_written_slot()
    ensures flush(ssa::example_frame(),witness(),seq![0int,2int,1int],3)==seq![99u64,99u64,99u64]
{
    lemma_witness();
}
pub proof fn wrong_intermediate_observation_is_final()
    ensures flush(ssa::example_frame(),witness(),seq![2int,0int,1int],1)==seq![99u64,99u64,10u64]
{
    lemma_witness();
}
pub proof fn wrong_duplicate_writeback_schedule()
    ensures valid_schedule(witness(),seq![0int,0int,1int,2int],3)
{
    let order=seq![0int,0int,1int,2int];
    if valid_schedule(witness(),order,3) { assert(distinct_slot(order,0,1)); }
}
pub proof fn wrong_untouched_slot_allowed()
    ensures valid_schedule(ssa::initial(seq![5u64,6u64]),seq![1int],2)
{
    let st=ssa::initial(seq![5u64,6u64]);let order=seq![1int];
    if valid_schedule(st,order,2) { assert(allowed_slot(st,order,0,2)); }
}
pub proof fn wrong_out_of_range_allowed()
    ensures valid_schedule(witness(),seq![-1int],3)
{
    let order=seq![-1int];
    if valid_schedule(witness(),order,3) { assert(allowed_slot(witness(),order,0,3)); }
}
} // verus
