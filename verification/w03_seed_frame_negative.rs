//! Three intentionally false postconditions. A type error or timeout is not evidence.
mod w03_seed_frame;
use vstd::prelude::*;
use w03_seed_frame::*;

verus! {

pub open spec fn sample() -> Seq<u8> {
    Seq::new(32, |i: int| if i == 24 { 0xa5u8 } else { 0x5au8 })
}

proof fn swapped_result_words()
    ensures read64(put(sample(), 8, 1, 2), 8) == 2,
{
    assert(valid(sample(), 8));
    result_frame(sample(), 8, 1, 2);
}

proof fn spuriously_grown_memory()
    ensures put(sample(), 8, 1, 2).len() == 48,
{
    assert(valid(sample(), 8));
    result_frame(sample(), 8, 1, 2);
}

proof fn clobbered_following_byte()
    ensures put(sample(), 8, 1, 2)[24] == 0u8,
{
    assert(valid(sample(), 8));
    result_frame(sample(), 8, 1, 2);
    assert(sample()[24] == 0xa5u8);
    assert(put(sample(), 8, 1, 2)[24] == sample()[24]);
}

} // verus!
