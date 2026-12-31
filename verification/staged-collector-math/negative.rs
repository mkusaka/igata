use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub open spec fn partial()->Collector { (seq![Some((true,11int)),None],1,seq![11int],false) }
pub open spec fn errors()->Collector { (seq![Some((false,99int)),Some((false,77int))],0,Seq::empty(),false) }
pub open spec fn all_ok()->Collector { (seq![Some((true,1int)),Some((true,2int)),Some((true,3int))],3,seq![1int,2int,3int],false) }
pub proof fn wrong_duplicate_accepted()
    ensures allowed(partial(),(0int,(true,22int)))
{
}
pub proof fn wrong_missing_commits()
    ensures finalize(partial(),seq![42int]).1==seq![11int]
{
    if all_complete(partial().0) { assert(filled(partial().0,1)); }
}
pub proof fn wrong_later_error_priority()
    ensures finalize(errors(),seq![42int]).2==Some((1int,77int))
{
    assert forall|i:int| 0<=i<2 implies #[trigger] filled(errors().0,i) by {}
}
pub proof fn wrong_failure_commits_staged()
    ensures finalize(errors(),seq![42int]).1==Seq::<int>::empty()
{
    assert forall|i:int| 0<=i<2 implies #[trigger] filled(errors().0,i) by {}
}
pub proof fn wrong_late_after_seal()
    ensures allowed(seal(all_ok()),(2int,(true,3int)))
{
    assert forall|i:int| 0<=i<3 implies #[trigger] filled(all_ok().0,i) by {}
}
pub proof fn wrong_arrival_order_output()
    ensures run(3,unordered_success(),3).2==seq![3int,1int,2int]
{
    lemma_unordered_witnesses();
}
} // verus
