//! Deliberately false UTF-16 scalar postconditions.
mod w03_utf16_scalar;
use w03_utf16_scalar::*;
use vstd::prelude::*;
verus! {

proof fn incorrect_supplementary_is_one_unit()
    ensures units(0x1f349u32)==1,
{ utf16_roundtrip(0x1f349u32); }

proof fn incorrect_reverse_order_decodes()
    ensures decode16(seq![0xdf49u16,0xd83cu16])==Some(0x1f349u32),
{ assert(!high(0xdf49u16)); }

proof fn incorrect_lone_high_is_a_scalar()
    ensures decode16(seq![0xd800u16])==Some(0xd800u32),
{ assert(high(0xd800u16)); }

proof fn incorrect_post_surrogate_bmp_is_two_units()
    ensures units(0xe000u32)==2,
{ utf16_roundtrip(0xe000u32); }

} // verus!
