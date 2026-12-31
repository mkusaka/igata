use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_total_sum_omits_weight()
    ensures sum(seq![3nat,4nat],2)==6
{
    reveal_with_fuel(sum,3);
}
pub proof fn wrong_individual_bound_is_global()
    ensures sum(seq![15nat,15nat],2)<=15
{
    reveal_with_fuel(sum,3);
}
pub proof fn wrong_count_bound_without_weight()
    ensures sum(seq![16nat],1)<=15
{
    reveal_with_fuel(sum,2);
}
pub proof fn wrong_rounding_no_total_cap()
    ensures rounded_numerator(u128max() as int,u128max() as int,256)<=u128max()
{
}
pub proof fn wrong_hot_subset_bound_removed()
    ensures rounded_numerator(20,10,1)<=20
{
}
} // verus
