use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_no_upper_clamp()
    ensures share(99,100,4)<=1
{
}
pub proof fn wrong_no_cold_feasibility()
    ensures 4-clamp(share(1,100,4),1,3)<=1
{
}
pub proof fn wrong_half_tie_truncated()
    ensures share(1,4,2)==0
{
}
pub proof fn wrong_duplicate_ordinal_removed()
    ensures split(seq![((7int,1nat),true),((7int,1nat),false),((7int,1nat),true)],3).0.len()==1
{
    reveal_with_fuel(split,4);
}
pub proof fn wrong_zero_weight_total_positive()
    ensures total_weight(seq![((0int,0nat),true),((1int,0nat),false)],2)>0
{
    reveal_with_fuel(total_weight,3);
}
} // verus
