//! Strict Unicode scalar sequences composed with the abstract memory32 string frame.
#[path="w03_utf8_scalar.rs"]
pub mod scalar_spec;
#[path="w03_string_frame.rs"]
pub mod memory_spec;
use scalar_spec::{scalar, width, encode, decode, scalar_roundtrip, accepted_bytes_are_canonical};
use memory_spec::{valid_view, put_string, string_frame, projected_ptr, projected_len, outside};
use vstd::prelude::*;
verus! {

pub open spec fn tail<T>(s:Seq<T>) -> Seq<T> recommends s.len()>0 {
    s.subrange(1,s.len() as int)
}
pub open spec fn valid_text(cs:Seq<u32>) -> bool decreases cs.len() {
    cs.len()==0 || (scalar(cs[0]) && valid_text(tail(cs)))
}
pub open spec fn byte_count(cs:Seq<u32>) -> nat decreases cs.len() {
    if cs.len()==0 { 0 } else { width(cs[0])+byte_count(tail(cs)) }
}
pub open spec fn encode_text(cs:Seq<u32>) -> Option<Seq<u8>> decreases cs.len() {
    if cs.len()==0 { Some(Seq::empty()) } else {
        match (encode(cs[0]), encode_text(tail(cs))) {
            (Some(h),Some(t)) => Some(h+t), _ => None,
        }
    }
}
pub open spec fn head_width(b:u8) -> nat {
    if b <= 0x7f {1} else if 0xc2 <= b <= 0xdf {2}
    else if 0xe0 <= b <= 0xef {3} else if 0xf0 <= b <= 0xf4 {4} else {0}
}
pub open spec fn decode_text(bs:Seq<u8>) -> Option<Seq<u32>> decreases bs.len() {
    if bs.len()==0 {Some(Seq::empty())} else {
        let n=head_width(bs[0]);
        if n==0 || n>bs.len() {None} else {
            let h=bs.subrange(0,n as int);
            let t=bs.subrange(n as int,bs.len() as int);
            match (decode(h),decode_text(t)) {
                (Some(c),Some(cs)) => Some(seq![c]+cs), _ => None,
            }
        }
    }
}

// A valid single scalar always exposes its entire shortest width at its lead byte.
proof fn consumed_prefix(h:Seq<u8>, c:u32, t:Seq<u8>)
    requires decode(h)==Some(c),
    ensures 1 <= h.len() <= 4,
        head_width((h+t)[0]) == h.len(),
        (h+t).subrange(0,h.len() as int) == h,
        (h+t).subrange(h.len() as int,(h+t).len() as int) == t,
{
    assert(h.len()==1 || h.len()==2 || h.len()==3 || h.len()==4);
    assert(head_width(h[0])==h.len());
    assert((h+t).subrange(0,h.len() as int) =~= h);
    assert((h+t).subrange(h.len() as int,(h+t).len() as int) =~= t);
}

pub proof fn text_roundtrip(cs:Seq<u32>)
    ensures match encode_text(cs) {
        None => !valid_text(cs),
        Some(bs) => valid_text(cs) && bs.len()==byte_count(cs) && decode_text(bs)==Some(cs),
    },
    decreases cs.len(),
{
    if cs.len()>0 {
        let c=cs[0];
        let t=tail(cs);
        scalar_roundtrip(c);
        text_roundtrip(t);
        if let (Some(h),Some(r))=(encode(c),encode_text(t)) {
            consumed_prefix(h,c,r);
            assert(seq![c]+t =~= cs);
            assert(decode_text(h+r)==Some(seq![c]+t));
        }
    }
}

pub proof fn accepted_text_canonical(bs:Seq<u8>)
    ensures match decode_text(bs) {
        None => true,
        Some(cs) => valid_text(cs) && byte_count(cs)==bs.len() && encode_text(cs)==Some(bs),
    },
    decreases bs.len(),
{
    if bs.len()>0 {
        let n=head_width(bs[0]);
        if 0<n<=bs.len() {
            let h=bs.subrange(0,n as int);
            let t=bs.subrange(n as int,bs.len() as int);
            accepted_text_canonical(t);
            accepted_bytes_are_canonical(h);
            if let (Some(c),Some(cs))=(decode(h),decode_text(t)) {
                assert(tail(seq![c]+cs) =~= cs);
                assert(h+t =~= bs);
                assert(encode_text(seq![c]+cs)==Some(h+t));
            }
        }
    }
}

pub open spec fn rendered(cs:Seq<u32>) -> Seq<u8> {
    match encode_text(cs) {Some(bs)=>bs, None=>Seq::empty()}
}
// Independent space precondition uses scalar widths, not "the encoding succeeded".
pub open spec fn capacity(m:Seq<u8>,d:int,ptr:u32,n:nat) -> bool {
    let p=ptr as int;
    m.len()<=4294967296 && 0<=d && d%4==0 && d+8<=m.len()
      && n<4294967296 && p+n<=m.len() && (n==0 || p+n<=d || d+8<=p)
}
pub proof fn text_descriptor(m:Seq<u8>,d:int,ptr:u32,cs:Seq<u32>)
    requires valid_text(cs), capacity(m,d,ptr,byte_count(cs)),
    ensures encode_text(cs)==Some(rendered(cs)),
        valid_view(m,d,ptr,rendered(cs)),
        projected_ptr(put_string(m,d,ptr,rendered(cs)),d)==ptr,
        projected_len(put_string(m,d,ptr,rendered(cs)),d) as int==byte_count(cs),
        put_string(m,d,ptr,rendered(cs)).len()==m.len(),
        put_string(m,d,ptr,rendered(cs)).subrange(ptr as int,ptr as int+byte_count(cs))==rendered(cs),
        decode_text(put_string(m,d,ptr,rendered(cs)).subrange(ptr as int,ptr as int+byte_count(cs)))==Some(cs),
        forall|i:int| 0<=i<m.len() && outside(i,d,8) && outside(i,ptr as int,byte_count(cs)) ==>
            #[trigger] put_string(m,d,ptr,rendered(cs))[i]==m[i],
{
    text_roundtrip(cs);
    let b=rendered(cs);
    assert(encode_text(cs)==Some(b));
    assert(valid_view(m,d,ptr,b));
    string_frame(m,d,ptr,b);
}

} // verus!
