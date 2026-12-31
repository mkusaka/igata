use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_drop_initial_oversize()
    ensures greedy_count(witness(),2,8)==0
{
    lemma_concrete_witness();
}
pub proof fn wrong_admit_later_overbudget()
    ensures greedy_count(seq![(0int,4nat),(1int,5nat)],2,8)==2
{
    reveal_with_fuel(fit_count,3);
}
pub proof fn wrong_body_count_cap()
    ensures greedy_count(seq![(0int,0nat),(1int,0nat),(2int,1nat)],2,8)==3
{
    lemma_greedy(seq![(0int,0nat),(1int,0nat),(2int,1nat)],2,8);
}
pub proof fn wrong_skip_ordinal()
    ensures flatten(partition(witness(),2,8,3))==seq![(0int,9nat),(2int,5nat)]
{
    lemma_concrete_witness();
}
} // verus
