use vstd::prelude::*;
#[path="positive.rs"] mod pos;
use pos::*;
verus! {
proof fn wrong_missing_dependency()
    ensures closed_at(seq![(1nat,0int,0int,9u64),(2nat,0int,0int,0u64)],set![1int],1)
{}
proof fn wrong_missing_root()
    ensures root_valid(seq![Some(0int)],set![],1,0)
{}
proof fn wrong_late_version()
    ensures valid_def((2nat,1int,0int,0u64),1,0)
{}
proof fn wrong_width()
    ensures add32(4294967296,1)==add64(4294967296,1)
{}
proof fn wrong_missing_scratch()
    ensures full_frame(seq![9u64,44u64],seq![5u64],seq![Some(0int),Some(0int)])
        ==full_frame(seq![9u64,44u64],seq![5u64],seq![Some(0int),None])
{
    assert(full_frame(seq![9u64,44u64],seq![5u64],seq![Some(0int),Some(0int)])[1]==5);
    assert(full_frame(seq![9u64,44u64],seq![5u64],seq![Some(0int),None])[1]==44);
}
}
