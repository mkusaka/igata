use vstd::prelude::*;
#[path="positive.rs"] mod pos;
use pos::*;
verus! {
proof fn wrong_reset_with_lease()
    ensures can_reset(flush_pending(take_pending(example())))
{lemma_local_taken_root_survives();}
proof fn wrong_stale_epoch()
    ensures handle_valid(alloc(reset(release_at(flush_pending(take_pending(example())),0)),leaf(9)),(3nat,0int))
{lemma_local_taken_root_survives();}
proof fn wrong_consumed_root()
    ensures release_at((3nat,seq![leaf(7),leaf(9)],Seq::<Handle>::empty(),seq![(3nat,0int),(3nat,1int)]),0).3==seq![(3nat,0int)]
{}
proof fn wrong_published_lease_reset()
    ensures can_reset(publish_at((3nat,seq![leaf(7)],Seq::<Handle>::empty(),seq![(3nat,0int)]),0))
{}
proof fn wrong_pending_reset()
    ensures can_reset(example())
{}
proof fn wrong_append_changes_render()
    ensures render(seq![leaf(7),leaf(9)],0)==seq![9u8]
{}
}
