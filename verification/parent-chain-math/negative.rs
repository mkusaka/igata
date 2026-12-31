use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_reverse_parent_order()
    ensures walk(wp(),wc(),Some(2int),3).0==seq![0int,0int,2int]
{
    lemma_nonvacuous_duplicate();
}
pub proof fn wrong_canonical_dedup()
    ensures event_trace(walk(wp(),wc(),Some(2int),3).0,9)==seq![(2int,9int),(0int,9int)]
{
    lemma_nonvacuous_duplicate();
}
pub proof fn wrong_budget_truncated_as_complete()
    ensures walk(wp(),wc(),Some(2int),2).1.is_none()
{
    reveal_with_fuel(walk,3);
}
pub proof fn wrong_self_cycle_admitted()
    ensures shape(seq![Some(0int)],seq![0int],seq![0nat],1)
{
    lemma_self_cycle_invalid(seq![Some(0int)],seq![0int],seq![0nat],1,0);
}
} // verus
