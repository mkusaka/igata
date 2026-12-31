use vstd::prelude::*;
#[path="positive.rs"] mod pos;
use pos::*;
use pos::dag::*;
verus! {
proof fn wrong_forward_single_pass()
    ensures closed_at(chain(),step(chain(),step(chain(),step(chain(),step(chain(),set![2int],0),1),2),3),1)
{}
proof fn wrong_missing_rhs()
    ensures closed_at(seq![(1nat,0int,0int,7u64),(1nat,0int,0int,9u64),(3nat,0int,1int,0u64)],set![0int,2int],2)
{}
proof fn wrong_missing_root()
    ensures set![2int].subset_of(set![0int,1int])
{}
proof fn wrong_unrelated_version()
    ensures close_down(chain(),set![2int],4).contains(3)
{
    lemma_concrete_chain();
}
proof fn wrong_forward_edge()
    ensures valid_def((2nat,1int,0int,0u64),0,0)
{}
}
