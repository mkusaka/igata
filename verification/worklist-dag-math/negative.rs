use vstd::prelude::*;
#[path="positive.rs"] mod pos;
use pos::*;
use pos::closure::*;
use pos::closure::dag::*;
verus! {
proof fn wrong_drop_dependency()
    ensures expanded_closed(chain(),(set![2int],Seq::<int>::empty(),1nat,1nat),2)
{}
proof fn wrong_drop_root()
    ensures roots_kept((set![0int],Seq::<int>::empty(),1nat,1nat),set![2int],2)
{}
proof fn wrong_incomplete_finish()
    ensures init(seq![2int]).1.len()==0
{}
proof fn wrong_extraneous_node()
    ensures inside((set![3int],Seq::<int>::empty(),1nat,1nat),set![0int,1int,2int],3)
{}
proof fn wrong_duplicate_fresh()
    ensures step_work(chain(),(set![0int],seq![0int],1nat,1nat)).2==2
{
    lemma_duplicate_pop_witness();
}
}
