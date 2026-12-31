//! Deliberate counterexamples on valid aligned, disjoint memory32 views.
mod w03_string_frame;
use vstd::prelude::*;
use w03_string_frame::*;
verus! {

pub open spec fn old() -> Seq<u8> { Seq::new(48, |i:int| 0xa5u8) }
// Exactly the UTF-8 bytes of two Unicode scalars, U+03BB and U+1F349.
pub open spec fn fruit() -> Seq<u8> { seq![0xceu8,0xbbu8,0xf0u8,0x9fu8,0x8du8,0x89u8] }

proof fn count_characters_instead_of_bytes()
    ensures projected_len(put_string(old(),4,24,fruit()),4) == 2,
{
    assert(fruit().len() == 6);
    assert(valid_view(old(),4,24,fruit()));
    string_frame(old(),4,24,fruit());
}

proof fn swap_descriptor_words()
    ensures projected_ptr(put_string(old(),4,24,fruit()),4) == 6,
{
    assert(fruit().len() == 6);
    assert(valid_view(old(),4,24,fruit()));
    string_frame(old(),4,24,fruit());
}

proof fn append_spurious_nul_to_empty_payload()
    ensures put_string(old(),4,24,Seq::empty())[24] == 0u8,
{
    assert(valid_view(old(),4,24,Seq::empty()));
    string_frame(old(),4,24,Seq::empty());
    assert(old()[24] == 0xa5u8);
    assert(put_string(old(),4,24,Seq::empty())[24] == old()[24]);
}

} // verus!
