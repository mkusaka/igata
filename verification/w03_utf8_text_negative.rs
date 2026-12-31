//! Deliberate counterexamples for complete UTF-8 scalar sequences.
mod w03_utf8_text;
use w03_utf8_text::*;
use vstd::prelude::*;
verus! {

proof fn an_invalid_interior_scalar_is_ignored()
    ensures encode_text(seq![0x41u32,0xd800u32,0x42u32]).is_some(),
{
    let s=seq![0x41u32,0xd800u32,0x42u32];
    text_roundtrip(s);
    assert(tail(s)[0]==0xd800u32);
    assert(!valid_text(tail(s)));
    assert(!valid_text(s));
}

proof fn embedded_nul_terminates_the_text()
    ensures decode_text(rendered(seq![0x41u32,0u32,0x42u32]))==Some(seq![0x41u32]),
{
    let s=seq![0x41u32,0u32,0x42u32];
    let t=tail(s); let u=tail(t); let v=tail(u);
    assert(v.len()==0);
    assert(valid_text(v));
    assert(u[0]==0x42u32 && valid_text(u));
    assert(t[0]==0u32 && valid_text(t));
    assert(s[0]==0x41u32 && valid_text(s));
    text_roundtrip(s);
    assert(decode_text(rendered(s))==Some(s));
}

proof fn empty_text_includes_a_nul_terminator()
    ensures encode_text(Seq::empty())==Some(seq![0u8]),
{ assert(encode_text(Seq::empty())==Some(Seq::<u8>::empty())); }

} // verus!
