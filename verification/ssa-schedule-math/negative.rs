use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_omitted_touched_slot()
    ensures schedule(sample(),3)==seq![0int]
{
    lemma_concrete_schedule();
}
pub proof fn wrong_included_untouched_slot()
    ensures schedule(sample(),3)==seq![0int,1int,2int]
{
    lemma_concrete_schedule();
}
pub proof fn wrong_duplicate_constructed()
    ensures schedule(sample(),3)==seq![0int,0int,2int]
{
    lemma_concrete_schedule();
}
pub proof fn wrong_descending_order()
    ensures schedule(sample(),3)==seq![2int,0int]
{
    lemma_concrete_schedule();
}
pub proof fn wrong_out_of_range_included()
    ensures schedule(sample(),3)==seq![0int,2int,3int]
{
    lemma_concrete_schedule();
}
} // verus
