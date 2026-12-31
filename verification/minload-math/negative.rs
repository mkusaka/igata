use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_stable_tie()
    ensures min_index(seq![0nat,0nat,0nat],3)==2
{
    reveal_with_fuel(min_index,4);
}
pub proof fn wrong_nonminimum()
    ensures min_index(seq![5nat,1nat,3nat],3)==0
{
    reveal_with_fuel(min_index,4);
}
pub proof fn wrong_spread_without_weight_bound()
    ensures spread(assign_load(seq![0nat,0nat],4),3)
{
    reveal_with_fuel(min_index,3);
    let l=assign_load(seq![0nat,0nat],4);
    assert(l =~= seq![4nat,0nat]);
    if spread(l,3) { assert(between(l,0,1,3)); }
}
pub proof fn wrong_zero_weights_fill_all_groups()
    ensures run(2,seq![(0int,0nat),(1int,0nat)],2).1[1].len()>0
{
    reveal_with_fuel(run,3);
    reveal_with_fuel(min_index,3);
}
} // verus
