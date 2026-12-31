use vstd::prelude::*;
#[path="positive.rs"] mod pos;
use pos::*;
use pos::worklist::*;
use pos::worklist::closure::dag::*;
verus! {
proof fn wrong_premature_empty()
    ensures run(repeated_edges(),init(seq![2int]),4).1.len()==0
{lemma_duplicate_chain();}
proof fn wrong_omit_duplicate_pops()
    ensures run(repeated_edges(),init(seq![2int]),5).3==run(repeated_edges(),init(seq![2int]),5).2
{lemma_duplicate_chain();}
proof fn wrong_smaller_bound()
    ensures run(repeated_edges(),init(seq![2int]),5).3<=1+run(repeated_edges(),init(seq![2int]),5).2
{lemma_duplicate_chain();}
proof fn wrong_revive_after_empty()
    ensures step_work(repeated_edges(),init(Seq::<int>::empty())).1.len()>0
{}
proof fn wrong_forward_edge()
    ensures valid_def((2nat,1int,0int,0u64),0,0)
{}
}
