use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_dedup()
    ensures stable_filter_prefix(witness(),2,6)==seq![9int,2int,7int]
{
    lemma_nonvacuous_ordered_witness();
}
pub proof fn wrong_sort()
    ensures stable_filter_prefix(witness(),2,6)==seq![2int,7int,9int,9int]
{
    lemma_nonvacuous_ordered_witness();
}
pub proof fn wrong_reverse_scan()
    ensures stable_filter_prefix(witness(),2,6)==seq![7int,9int,2int,9int]
{
    lemma_nonvacuous_ordered_witness();
}
pub proof fn wrong_signature_leak()
    ensures stable_filter_prefix(witness(),2,6)==seq![9int,42int,2int,9int,3int,7int]
{
    lemma_nonvacuous_ordered_witness();
}
pub proof fn wrong_prefix_skip_matching_event()
    ensures stable_filter_prefix(witness(),2,5)==stable_filter_prefix(witness(),2,6)
{
    reveal_with_fuel(stable_filter_prefix,7);
}
pub proof fn wrong_signature_index()
    ensures event_valid(3,(3int,9int))
{
}
} // verus
