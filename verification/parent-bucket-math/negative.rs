use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_function_order()
    requires reference_base(positive::parent_for_test(),positive::canon_for_test(),3,witness_functions()).len()==3
    ensures reference_base(positive::parent_for_test(),positive::canon_for_test(),3,witness_functions())[0]==seq![7int,7int,9int,9int]
{
    lemma_composed_witness();
}
pub proof fn wrong_duplicate_suppression()
    ensures lazy_base(positive::parent_for_test(),positive::canon_for_test(),3,witness_functions(),3)[0]==seq![9int,7int]
{
    lemma_composed_witness();
}
pub proof fn wrong_repeated_drain_observer()
    ensures positive::witness_trace()==seq![Some(7int),Some(7int),Some(7int),Some(9int),None::<int>]
{
    lemma_composed_witness();
}
pub proof fn wrong_empty_observer()
    ensures positive::witness_trace()==seq![Some(7int),Some(7int),Some(9int),Some(9int),Some(9int)]
{
    lemma_composed_witness();
}
} // verus
