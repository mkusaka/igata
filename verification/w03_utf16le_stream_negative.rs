//! False UTF-16LE byte stream claims. No solver failure outside these ensures is accepted.
mod w03_utf16le_stream;
use w03_utf16le_stream::*;
use vstd::prelude::*;
verus! {

proof fn incorrect_endian_swap_is_invisible()
    ensures head(seq![0x00u8,0x41u8])==Some((0x41u32,2nat)),
{ assert(word(seq![0x00u8,0x41u8],0)==Some(0x4100u16)); }

proof fn incorrect_trailing_odd_byte_is_ignored()
    ensures decode(seq![0x41u8,0u8,0xffu8])==Some(seq![0x41u32]),
{
    let s=seq![0x41u8,0u8,0xffu8]; let t=s.subrange(2,3);
    assert(head(s)==Some((0x41u32,2nat))); truncated(t);
    assert(decode(t).is_none()); assert(decode(s).is_none());
}

proof fn incorrect_split_surrogate_is_complete()
    ensures head(seq![0x3cu8,0xd8u8,0x49u8]).is_some(),
{ let s=seq![0x3cu8,0xd8u8,0x49u8]; truncated(s); assert(unit::high(word(s,0).unwrap())); }

proof fn incorrect_empty_stream_has_terminator()
    ensures encode(Seq::<u32>::empty())==Some(seq![0u8,0u8]),
{ assert(encode(Seq::<u32>::empty())==Some(Seq::<u8>::empty())); }

} // verus!
