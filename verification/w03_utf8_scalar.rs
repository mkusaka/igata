//! Independent strict shortest-form UTF-8 over one Unicode scalar; no native string library.
use vstd::prelude::*;
verus! {

pub open spec fn scalar(c:u32) -> bool {
    c <= 0x10ffffu32 && (c < 0xd800u32 || c > 0xdfffu32)
}
pub open spec fn width(c:u32) -> nat {
    if !scalar(c) { 0 } else if c <= 0x7f { 1 } else if c <= 0x7ff { 2 }
    else if c <= 0xffff { 3 } else { 4 }
}

pub open spec fn shape1(b0:u8) -> bool {
    b0 <= 0x7fu8
}
pub open spec fn value1(b0:u8) -> u32 {
    ((b0 & 0x7fu8) as u32)
}

pub open spec fn shape2(b0:u8, b1:u8) -> bool {
    0xc2u8 <= b0 && b0 <= 0xdfu8 && 0x80u8 <= b1 && b1 <= 0xbfu8
}
pub open spec fn value2(b0:u8, b1:u8) -> u32 {
    (((b0 & 0x1fu8) as u32) << 6u32) | ((b1 & 0x3fu8) as u32)
}

pub open spec fn shape3(b0:u8, b1:u8, b2:u8) -> bool {
    0xe0u8 <= b0 && b0 <= 0xefu8 && 0x80u8 <= b1 && b1 <= 0xbfu8 && 0x80u8 <= b2 && b2 <= 0xbfu8 && (b0 != 0xe0u8 || b1 >= 0xa0u8) && (b0 != 0xedu8 || b1 < 0xa0u8)
}
pub open spec fn value3(b0:u8, b1:u8, b2:u8) -> u32 {
    (((b0 & 0x0fu8) as u32) << 12u32) | (((b1 & 0x3fu8) as u32) << 6u32) | ((b2 & 0x3fu8) as u32)
}

pub open spec fn shape4(b0:u8, b1:u8, b2:u8, b3:u8) -> bool {
    0xf0u8 <= b0 && b0 <= 0xf4u8 && 0x80u8 <= b1 && b1 <= 0xbfu8 && 0x80u8 <= b2 && b2 <= 0xbfu8 && 0x80u8 <= b3 && b3 <= 0xbfu8 && (b0 != 0xf0u8 || b1 >= 0x90u8) && (b0 != 0xf4u8 || b1 < 0x90u8)
}
pub open spec fn value4(b0:u8, b1:u8, b2:u8, b3:u8) -> u32 {
    (((b0 & 0x07u8) as u32) << 18u32) | (((b1 & 0x3fu8) as u32) << 12u32) | (((b2 & 0x3fu8) as u32) << 6u32) | ((b3 & 0x3fu8) as u32)
}

pub open spec fn encode(c:u32) -> Option<Seq<u8>> {
    if !scalar(c) { None }
    else if width(c) == 1 { Some(seq![c as u8]) }
    else if width(c) == 2 { Some(seq![(0xc0u8 | ((c >> 6u32) as u8)), (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8))]) }
    else if width(c) == 3 { Some(seq![(0xe0u8 | ((c >> 12u32) as u8)), (0x80u8 | (((c >> 6u32) as u8) & 0x3fu8)), (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8))]) }
    else { Some(seq![(0xf0u8 | ((c >> 18u32) as u8)), (0x80u8 | (((c >> 12u32) as u8) & 0x3fu8)), (0x80u8 | (((c >> 6u32) as u8) & 0x3fu8)), (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8))]) }
}

pub open spec fn decode(s:Seq<u8>) -> Option<u32> {
    if s.len() == 1 && shape1(s[0]) { Some(value1(s[0])) }
    else if s.len() == 2 && shape2(s[0],s[1]) { Some(value2(s[0],s[1])) }
    else if s.len() == 3 && shape3(s[0],s[1],s[2]) { Some(value3(s[0],s[1],s[2])) }
    else if s.len() == 4 && shape4(s[0],s[1],s[2],s[3]) { Some(value4(s[0],s[1],s[2],s[3])) }
    else { None }
}

proof fn forward1(c:u32, b0:u8)
    requires c <= 0x7fu32,
        b0 == c as u8,
    ensures shape1(b0), value1(b0) == c,
{
    assert((b0 <= 0x7fu8) && (((b0 & 0x7fu8) as u32)) == c) by(bit_vector)
        requires c <= 0x7fu32,
            b0 == c as u8;
}

proof fn reverse1(b0:u8)
    requires shape1(b0),
    ensures scalar(value1(b0)), width(value1(b0)) == 1,
        encode(value1(b0)) == Some(seq![b0]),
{
    let c=value1(b0);
    assert((c <= 0x7fu32) && (b0 == c as u8)) by(bit_vector)
        requires b0 <= 0x7fu8, c == (((b0 & 0x7fu8) as u32));
}

proof fn forward2(c:u32, b0:u8, b1:u8)
    requires 0x80u32 <= c && c <= 0x7ffu32,
        b0 == (0xc0u8 | ((c >> 6u32) as u8)),
        b1 == (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8)),
    ensures shape2(b0,b1), value2(b0,b1) == c,
{
    assert((0xc2u8 <= b0 && b0 <= 0xdfu8 && 0x80u8 <= b1 && b1 <= 0xbfu8) && ((((b0 & 0x1fu8) as u32) << 6u32) | ((b1 & 0x3fu8) as u32)) == c) by(bit_vector)
        requires 0x80u32 <= c && c <= 0x7ffu32,
            b0 == (0xc0u8 | ((c >> 6u32) as u8)),
            b1 == (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8));
}

proof fn reverse2(b0:u8, b1:u8)
    requires shape2(b0,b1),
    ensures scalar(value2(b0,b1)), width(value2(b0,b1)) == 2,
        encode(value2(b0,b1)) == Some(seq![b0,b1]),
{
    let c=value2(b0,b1);
    assert((0x80u32 <= c && c <= 0x7ffu32) && (b0 == (0xc0u8 | ((c >> 6u32) as u8))) && (b1 == (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8)))) by(bit_vector)
        requires 0xc2u8 <= b0 && b0 <= 0xdfu8 && 0x80u8 <= b1 && b1 <= 0xbfu8, c == ((((b0 & 0x1fu8) as u32) << 6u32) | ((b1 & 0x3fu8) as u32));
}

proof fn forward3(c:u32, b0:u8, b1:u8, b2:u8)
    requires 0x800u32 <= c && c <= 0xffffu32 && (c < 0xd800u32 || c > 0xdfffu32),
        b0 == (0xe0u8 | ((c >> 12u32) as u8)),
        b1 == (0x80u8 | (((c >> 6u32) as u8) & 0x3fu8)),
        b2 == (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8)),
    ensures shape3(b0,b1,b2), value3(b0,b1,b2) == c,
{
    assert((0xe0u8 <= b0 && b0 <= 0xefu8 && 0x80u8 <= b1 && b1 <= 0xbfu8 && 0x80u8 <= b2 && b2 <= 0xbfu8 && (b0 != 0xe0u8 || b1 >= 0xa0u8) && (b0 != 0xedu8 || b1 < 0xa0u8)) && ((((b0 & 0x0fu8) as u32) << 12u32) | (((b1 & 0x3fu8) as u32) << 6u32) | ((b2 & 0x3fu8) as u32)) == c) by(bit_vector)
        requires 0x800u32 <= c && c <= 0xffffu32 && (c < 0xd800u32 || c > 0xdfffu32),
            b0 == (0xe0u8 | ((c >> 12u32) as u8)),
            b1 == (0x80u8 | (((c >> 6u32) as u8) & 0x3fu8)),
            b2 == (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8));
}

proof fn reverse3(b0:u8, b1:u8, b2:u8)
    requires shape3(b0,b1,b2),
    ensures scalar(value3(b0,b1,b2)), width(value3(b0,b1,b2)) == 3,
        encode(value3(b0,b1,b2)) == Some(seq![b0,b1,b2]),
{
    let c=value3(b0,b1,b2);
    assert((0x800u32 <= c && c <= 0xffffu32 && (c < 0xd800u32 || c > 0xdfffu32)) && (b0 == (0xe0u8 | ((c >> 12u32) as u8))) && (b1 == (0x80u8 | (((c >> 6u32) as u8) & 0x3fu8))) && (b2 == (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8)))) by(bit_vector)
        requires 0xe0u8 <= b0 && b0 <= 0xefu8 && 0x80u8 <= b1 && b1 <= 0xbfu8 && 0x80u8 <= b2 && b2 <= 0xbfu8 && (b0 != 0xe0u8 || b1 >= 0xa0u8) && (b0 != 0xedu8 || b1 < 0xa0u8), c == ((((b0 & 0x0fu8) as u32) << 12u32) | (((b1 & 0x3fu8) as u32) << 6u32) | ((b2 & 0x3fu8) as u32));
}

proof fn forward4(c:u32, b0:u8, b1:u8, b2:u8, b3:u8)
    requires 0x10000u32 <= c && c <= 0x10ffffu32,
        b0 == (0xf0u8 | ((c >> 18u32) as u8)),
        b1 == (0x80u8 | (((c >> 12u32) as u8) & 0x3fu8)),
        b2 == (0x80u8 | (((c >> 6u32) as u8) & 0x3fu8)),
        b3 == (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8)),
    ensures shape4(b0,b1,b2,b3), value4(b0,b1,b2,b3) == c,
{
    assert((0xf0u8 <= b0 && b0 <= 0xf4u8 && 0x80u8 <= b1 && b1 <= 0xbfu8 && 0x80u8 <= b2 && b2 <= 0xbfu8 && 0x80u8 <= b3 && b3 <= 0xbfu8 && (b0 != 0xf0u8 || b1 >= 0x90u8) && (b0 != 0xf4u8 || b1 < 0x90u8)) && ((((b0 & 0x07u8) as u32) << 18u32) | (((b1 & 0x3fu8) as u32) << 12u32) | (((b2 & 0x3fu8) as u32) << 6u32) | ((b3 & 0x3fu8) as u32)) == c) by(bit_vector)
        requires 0x10000u32 <= c && c <= 0x10ffffu32,
            b0 == (0xf0u8 | ((c >> 18u32) as u8)),
            b1 == (0x80u8 | (((c >> 12u32) as u8) & 0x3fu8)),
            b2 == (0x80u8 | (((c >> 6u32) as u8) & 0x3fu8)),
            b3 == (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8));
}

proof fn reverse4(b0:u8, b1:u8, b2:u8, b3:u8)
    requires shape4(b0,b1,b2,b3),
    ensures scalar(value4(b0,b1,b2,b3)), width(value4(b0,b1,b2,b3)) == 4,
        encode(value4(b0,b1,b2,b3)) == Some(seq![b0,b1,b2,b3]),
{
    let c=value4(b0,b1,b2,b3);
    assert((0x10000u32 <= c && c <= 0x10ffffu32) && (b0 == (0xf0u8 | ((c >> 18u32) as u8))) && (b1 == (0x80u8 | (((c >> 12u32) as u8) & 0x3fu8))) && (b2 == (0x80u8 | (((c >> 6u32) as u8) & 0x3fu8))) && (b3 == (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8)))) by(bit_vector)
        requires 0xf0u8 <= b0 && b0 <= 0xf4u8 && 0x80u8 <= b1 && b1 <= 0xbfu8 && 0x80u8 <= b2 && b2 <= 0xbfu8 && 0x80u8 <= b3 && b3 <= 0xbfu8 && (b0 != 0xf0u8 || b1 >= 0x90u8) && (b0 != 0xf4u8 || b1 < 0x90u8), c == ((((b0 & 0x07u8) as u32) << 18u32) | (((b1 & 0x3fu8) as u32) << 12u32) | (((b2 & 0x3fu8) as u32) << 6u32) | ((b3 & 0x3fu8) as u32));
}

pub proof fn scalar_roundtrip(c:u32)
    ensures match encode(c) {
        None => !scalar(c) && width(c) == 0,
        Some(s) => scalar(c) && s.len() == width(c) && decode(s) == Some(c),
    },
{
    if scalar(c) {
        if width(c) == 1 { forward1(c, c as u8); }
        else if width(c) == 2 { forward2(c, (0xc0u8 | ((c >> 6u32) as u8)), (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8))); }
        else if width(c) == 3 { forward3(c, (0xe0u8 | ((c >> 12u32) as u8)), (0x80u8 | (((c >> 6u32) as u8) & 0x3fu8)), (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8))); }
        else { forward4(c, (0xf0u8 | ((c >> 18u32) as u8)), (0x80u8 | (((c >> 12u32) as u8) & 0x3fu8)), (0x80u8 | (((c >> 6u32) as u8) & 0x3fu8)), (0x80u8 | (((c >> 0u32) as u8) & 0x3fu8))); }
    }
}

pub proof fn accepted_bytes_are_canonical(s:Seq<u8>)
    ensures match decode(s) {
        None => true,
        Some(c) => scalar(c) && width(c) == s.len() && encode(c) == Some(s),
    },
{
    if s.len() == 1 && shape1(s[0]) {
        reverse1(s[0]);
        assert(s =~= seq![s[0]]);
    }
    else if s.len() == 2 && shape2(s[0],s[1]) {
        reverse2(s[0],s[1]);
        assert(s =~= seq![s[0],s[1]]);
    }
    else if s.len() == 3 && shape3(s[0],s[1],s[2]) {
        reverse3(s[0],s[1],s[2]);
        assert(s =~= seq![s[0],s[1],s[2]]);
    }
    else if s.len() == 4 && shape4(s[0],s[1],s[2],s[3]) {
        reverse4(s[0],s[1],s[2],s[3]);
        assert(s =~= seq![s[0],s[1],s[2],s[3]]);
    }
}

} // verus!
