//! Wrong Latin-1 / UTF-8 transport claims.
mod w03_latin1;
use w03_latin1::*;
use vstd::prelude::*;
verus! {
proof fn incorrect_high_byte_is_unchanged()
    ensures optimized(seq![233u8])==seq![233u8],
{let s=seq![233u8];old_and_new(s);assert(!ascii(s));}
proof fn incorrect_utf8_looking_input_becomes_one_scalar()
    ensures chars(seq![195u8,169u8]).len()==1,
{old_and_new(seq![195u8,169u8]);}
proof fn incorrect_nul_terminates()
    ensures chars(seq![65u8,0u8,66u8]).len()==1,
{old_and_new(seq![65u8,0u8,66u8]);}
proof fn incorrect_empty_inserts_a_terminator()
    ensures optimized(Seq::empty())==seq![0u8],
{let s=Seq::<u8>::empty();old_and_new(s);assert(ascii(s));}
} // verus!
