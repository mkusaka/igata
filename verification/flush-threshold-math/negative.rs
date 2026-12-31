use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub open spec fn both()->State {
    (Seq::empty(),seq![(1int,3nat)],seq![(2int,4nat)])
}
pub open spec fn boundary()->Event { (false,None,true) }
pub proof fn wrong_equal_threshold_flushes()
    ensures needs_flush(seq![(1int,5nat)],false,5)
{
    reveal_with_fuel(bytes,3);
}
pub proof fn wrong_oversized_buffer_part_disallowed()
    ensures step(initial(),(false,Some((1int,8nat)),false),5).0.len()==0
{
    reveal_with_fuel(bytes,3);
}
pub proof fn wrong_boundary_keeps_pending()
    ensures step(both(),boundary(),5).1.len()>0
{
}
pub proof fn wrong_hot_first()
    ensures step(both(),boundary(),5).0==seq![(true,seq![(2int,4nat)]),(false,seq![(1int,3nat)])]
{
}
pub proof fn wrong_empty_boundary_part()
    ensures step(initial(),boundary(),5).0.len()==1
{
}
} // verus
