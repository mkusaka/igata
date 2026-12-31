//! Intentionally false scalar/byte conclusions for the strict UTF-8 model.
mod w03_utf8_scalar;
use w03_utf8_scalar::*;
use vstd::prelude::*;
verus! {

proof fn lambda_fits_one_byte()
    ensures width(0x03bbu32) == 1,
{ scalar_roundtrip(0x03bbu32); }

proof fn accept_overlong_nul()
    ensures decode(seq![0xc0u8,0x80u8]) == Some(0u32),
{ assert(!shape2(0xc0u8,0x80u8)); }

proof fn encode_a_surrogate()
    ensures encode(0xd800u32).is_some(),
{ assert(!scalar(0xd800u32)); }

proof fn accept_above_last_scalar()
    ensures decode(seq![0xf4u8,0x90u8,0x80u8,0x80u8]) == Some(0x110000u32),
{ assert(!shape4(0xf4u8,0x90u8,0x80u8,0x80u8)); }

} // verus!
