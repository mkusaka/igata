use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub open spec fn earlier_pending()->State { (Seq::empty(),seq![10int],Seq::empty()) }
pub open spec fn later_direct()->Event { (false,Seq::empty(),seq![seq![20int]],true,false,false) }
pub open spec fn both_pending()->State { (Seq::empty(),seq![1int],seq![2int]) }
pub open spec fn boundary()->Event { (false,Seq::empty(),Seq::empty(),true,false,false) }
pub proof fn wrong_direct_never_overtakes_pending()
    ensures step(earlier_pending(),later_direct()).0==seq![(false,seq![10int]),(false,seq![20int])]
{
    reveal_with_fuel(direct_parts,3);
}
pub proof fn wrong_hot_flush_before_cold()
    ensures step(both_pending(),boundary()).0==seq![(true,seq![2int]),(false,seq![1int])]
{
    let s=step(both_pending(),boundary());assert(s.0 =~= seq![(false,seq![1int]),(true,seq![2int])]);
}
pub proof fn wrong_duplicate_token_removed()
    ensures state_count(step(initial(),(false,seq![7int,7int],Seq::empty(),true,false,false)),7)==1
{
    reveal_with_fuel(file_count,3);reveal_with_fuel(count,4);
}
pub proof fn wrong_empty_file_emitted()
    ensures step(initial(),boundary()).0.len()==1
{
}
pub proof fn wrong_final_boundary_leaves_pending()
    ensures step(earlier_pending(),boundary()).1.len()>0
{
}
} // verus
