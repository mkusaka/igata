//! False ASCII shortcut claims.
mod w03_utf16_ascii;
use w03_utf16_ascii::*;
use vstd::prelude::*;
verus! {
proof fn incorrect_fourth_high_bit_is_clear()
    ensures mask(pack(0,0,0,128)),
{mask_lanes(0,0,0,128);}
proof fn incorrect_nonascii_tail_ignored()
    ensures fast(seq![0x80u8,0u8]),
{let s=seq![0x80u8,0u8];blocks(s);assert(at(s,0)==128);}
proof fn incorrect_big_endian_ascii_accepted()
    ensures fast(seq![0u8,65u8]),
{let s=seq![0u8,65u8];blocks(s);assert(at(s,0)==16640);}
proof fn incorrect_shortcut_rejection_is_bad_text()
    ensures utf::decode(seq![0x80u8,0u8]).is_none(),
{
    let s=seq![0x80u8,0u8];
    assert(utf::head(s)==Some((128u32,2nat)));
    let t=s.subrange(2,s.len() as int);
    assert(t.len()==0);
    assert(utf::decode(t)==Some(Seq::<u32>::empty()));
    reveal_with_fuel(utf::decode,3);
    assert(utf::decode(s)==Some(seq![128u32]+Seq::<u32>::empty()));
    assert(utf::decode(s).is_some());
}
} // verus!
