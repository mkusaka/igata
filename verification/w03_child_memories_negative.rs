//! Three false conclusions about an abstract resolved child-memory map.
mod w03_child_memories;
use vstd::prelude::*;
use w03_child_memories::*;
verus! {

pub open spec fn two_mems() -> Seq<Seq<u8>> {
    seq![Seq::new(32,|i:int|0u8),Seq::new(32,|i:int|0x77u8)]
}
pub open spec fn distinct_map() -> Seq<int> { seq![0int,1int] }

proof fn different_names_always_admit_private_write()
    ensures guarded(witness_mem(),alias_map(),0,1,4,24,witness_bytes()) != Decision::Aliased,
{ alias_witness(); }

proof fn aliased_observer_still_sees_old_byte()
    ensures direct(witness_mem(),0,4,24,witness_bytes())[alias_map()[1]][24] == 0u8,
{ alias_witness(); }

proof fn distinct_sibling_payload_is_overwritten()
    ensures direct(two_mems(),0,4,24,witness_bytes())[1][24] == 0x61u8,
{
    assert(string_spec::valid_view(two_mems()[0],4,24,witness_bytes()));
    disjoint_capture(two_mems(),distinct_map(),0,1,4,24,witness_bytes());
    assert(two_mems()[1][24] == 0x77u8);
}

} // verus!
