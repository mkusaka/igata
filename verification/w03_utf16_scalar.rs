//! Strict one-scalar UTF-16: mathematical surrogate arithmetic, no native encoder calls.
#[path="w03_utf8_scalar.rs"]
pub mod utf8;
use utf8::{scalar, accepted_bytes_are_canonical};
use vstd::prelude::*;
verus! {

pub open spec fn high(u:u16) -> bool { 0xd800u16<=u<=0xdbffu16 }
pub open spec fn low(u:u16) -> bool { 0xdc00u16<=u<=0xdfffu16 }
pub open spec fn units(c:u32) -> nat {
    if !scalar(c) {0} else if c<=0xffff {1} else {2}
}
pub open spec fn hi_unit(c:u32) -> u16 {
    (55296+(c as int-65536)/1024) as u16
}
pub open spec fn lo_unit(c:u32) -> u16 {
    (56320+(c as int-65536)%1024) as u16
}
pub open spec fn from_pair(h:u16,l:u16) -> u32 {
    (65536+1024*(h as int-55296)+(l as int-56320)) as u32
}
pub open spec fn encode16(c:u32) -> Option<Seq<u16>> {
    if !scalar(c) {None} else if c<=0xffff {Some(seq![c as u16])}
    else {Some(seq![hi_unit(c),lo_unit(c)])}
}
pub open spec fn decode16(s:Seq<u16>) -> Option<u32> {
    if s.len()==1 && !high(s[0]) && !low(s[0]) {Some(s[0] as u32)}
    else if s.len()==2 && high(s[0]) && low(s[1]) {Some(from_pair(s[0],s[1]))}
    else {None}
}

pub proof fn supplementary_pair(c:u32)
    requires 0x10000u32<=c<=0x10ffffu32,
    ensures high(hi_unit(c)), low(lo_unit(c)), from_pair(hi_unit(c),lo_unit(c))==c,
{
    let x=c as int-65536;
    assert(0<=x<=1048575);
    assert(0<=x/1024<=1023); assert(0<=x%1024<=1023);
    assert(x==1024*(x/1024)+x%1024);
}
pub proof fn canonical_pair(h:u16,l:u16)
    requires high(h),low(l),
    ensures scalar(from_pair(h,l)), 0x10000u32<=from_pair(h,l)<=0x10ffffu32,
        hi_unit(from_pair(h,l))==h, lo_unit(from_pair(h,l))==l,
{
    let a=h as int-55296; let b=l as int-56320; let x=1024*a+b;
    assert(0<=a<=1023 && 0<=b<=1023);
    assert(0<=x<=1048575); assert(x/1024==a); assert(x%1024==b);
    assert(from_pair(h,l) as int==65536+x);
}
pub proof fn utf16_roundtrip(c:u32)
    ensures match encode16(c) {
        None => !scalar(c) && units(c)==0,
        Some(s) => scalar(c) && s.len()==units(c) && decode16(s)==Some(c),
    },
{
    if scalar(c) && c>0xffff { supplementary_pair(c); }
    else if scalar(c) {
        assert(!high(c as u16) && !low(c as u16));
    }
}
pub proof fn accepted_utf16_canonical(s:Seq<u16>)
    ensures match decode16(s) {
        None=>true, Some(c)=>scalar(c) && units(c)==s.len() && encode16(c)==Some(s)
    },
{
    if s.len()==1 && !high(s[0]) && !low(s[0]) {
        assert(s =~= seq![s[0]]);
    } else if s.len()==2 && high(s[0]) && low(s[1]) {
        canonical_pair(s[0],s[1]); assert(s =~= seq![s[0],s[1]]);
    }
}
// A successful strict UTF-8 (one-scalar) input round-trips through the independent
// code-unit model; neither conversion is an appeal to a Rust Unicode routine.
pub proof fn utf8_via_utf16(bs:Seq<u8>)
    ensures match utf8::decode(bs) {
        None=>true,
        Some(c)=>encode16(c).is_some() && decode16(encode16(c).unwrap())==Some(c)
              && utf8::encode(c)==Some(bs),
    },
{
    accepted_bytes_are_canonical(bs);
    if let Some(c)=utf8::decode(bs) {utf16_roundtrip(c);}
}
} // verus!
