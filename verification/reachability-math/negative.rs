use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_reverse_bucket_order()
    ensures eager_step((seq![1int],seq![seq![4int,4int,7int]],Seq::<Event>::empty()),(1int,0int)).0==seq![1int,7int,4int,4int]
{
    lemma_nonvacuous_drain();
}
pub proof fn wrong_dedup_body_ids()
    ensures eager_step((seq![1int],seq![seq![4int,4int,7int]],Seq::<Event>::empty()),(1int,0int)).0==seq![1int,4int,7int]
{
    lemma_nonvacuous_drain();
}
pub proof fn wrong_repeated_drain()
    ensures eager_step(eager_step((seq![1int],seq![seq![4int,4int,7int]],Seq::<Event>::empty()),(1int,0int)),(1int,0int)).0==seq![1int,4int,4int,7int,4int,4int,7int]
{
}
pub proof fn wrong_fifo_pop()
    ensures observed(seq![1int,4int,4int,7int])==Some(1int)
{
    lemma_duplicate_order_witness();
}
pub proof fn wrong_missing_duplicate_event()
    ensures observed(remove_last(remove_last(seq![1int,4int,4int,7int])))==Some(1int)
{
    lemma_duplicate_order_witness();
}
pub proof fn wrong_empty_observer()
    ensures observed(Seq::<Id>::empty())==Some(0int)
{
}
} // verus
