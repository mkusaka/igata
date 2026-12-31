//! Independent strict UTF-16LE byte stream. No native encoder or guest memory call.
#[path="w03_utf16_scalar.rs"]
pub mod unit;
use unit::{units,high,low,from_pair,encode16,utf16_roundtrip,accepted_utf16_canonical};
use unit::utf8::scalar;
use vstd::prelude::*;
verus! {

pub open spec fn bytes(u:u16)->Seq<u8> {
    seq![(u as int%256) as u8,(u as int/256) as u8]
}
// Every word load goes through this half-open checked range.
pub open spec fn word(s:Seq<u8>,i:nat)->Option<u16> {
    if i+2>s.len() {None}
    else {Some((s[i as int] as int + 256*s[i as int+1] as int) as u16)}
}
pub proof fn split_word(u:u16)
    ensures word(bytes(u),0)==Some(u),
{
    assert(u as int==256*(u as int/256)+u as int%256);
}
pub proof fn join_bytes(s:Seq<u8>,i:nat)
    requires i+2<=s.len(),
    ensures word(s,i).is_some(), bytes(word(s,i).unwrap())==s.subrange(i as int,i as int+2),
{
    let a=s[i as int] as int; let b=s[i as int+1] as int;
    assert(0<=a+256*b<=65535);
    assert((a+256*b)%256==a); assert((a+256*b)/256==b);
    assert(bytes(word(s,i).unwrap()) =~= s.subrange(i as int,i as int+2));
}
pub open spec fn one(c:u32)->Option<Seq<u8>> {
    match encode16(c) {
        None=>None, Some(us)=>if us.len()==1 {Some(bytes(us[0]))}
            else if us.len()==2 {Some(bytes(us[0])+bytes(us[1]))} else {None},
    }
}
// Do not read the next scalar to decide this one. No skipping malformed units.
pub open spec fn head(s:Seq<u8>)->Option<(u32,nat)> {
    match word(s,0) {
        None=>None, Some(h)=>if high(h) {
            match word(s,2) {
                Some(l)=>if low(l) {Some((from_pair(h,l),4nat))} else {None}, None=>None,
            }
        } else if low(h) {None} else {Some((h as u32,2nat))},
    }
}
pub proof fn truncated(s:Seq<u8>)
    ensures s.len()<2 ==> word(s,0).is_none() && head(s).is_none(),
        s.len()<4 ==> word(s,2).is_none(),
        s.len()<4 && word(s,0).is_some() && high(word(s,0).unwrap()) ==> head(s).is_none(),
        word(s,0).is_some() && low(word(s,0).unwrap()) ==> head(s).is_none(),
{}
pub proof fn consumes_own_prefix(c:u32,t:Seq<u8>)
    ensures match one(c) {
        None=>!scalar(c), Some(h)=>scalar(c) && h.len()==2*units(c) && head(h+t)==Some((c,h.len()))
            && (h+t).subrange(h.len() as int,(h+t).len() as int)==t,
    },
{
    utf16_roundtrip(c);
    if let Some(us)=encode16(c) {
        let h=one(c).unwrap();
        split_word(us[0]);
        assert(word(h+t,0)==word(bytes(us[0]),0));
        if us.len()==2 {
            split_word(us[1]); assert(word(h+t,2)==word(bytes(us[1]),0));
        }
        assert((h+t).subrange(h.len() as int,(h+t).len() as int) =~= t);
    }
}
pub proof fn accepted_head(s:Seq<u8>)
    ensures match head(s) {
        None=>true, Some((c,n))=>scalar(c) && (n==2 || n==4) && n<=s.len()
            && one(c)==Some(s.subrange(0,n as int)) && 2*units(c)==n,
    },
{
    if let Some((c,n))=head(s) {
        join_bytes(s,0); let h=word(s,0).unwrap();
        if high(h) {
            join_bytes(s,2); let l=word(s,2).unwrap();
            accepted_utf16_canonical(seq![h,l]);
            assert(bytes(h)+bytes(l) =~= s.subrange(0,4));
        } else {
            accepted_utf16_canonical(seq![h]);
        }
    }
}

pub open spec fn rest<T>(s:Seq<T>) -> Seq<T> recommends s.len()>0 {s.subrange(1,s.len() as int)}
pub open spec fn valid(cs:Seq<u32>)->bool decreases cs.len() {
    cs.len()==0 || (scalar(cs[0]) && valid(rest(cs)))
}
pub open spec fn encoded_len(cs:Seq<u32>)->nat decreases cs.len() {
    if cs.len()==0 {0} else {2*units(cs[0])+encoded_len(rest(cs))}
}
pub open spec fn encode(cs:Seq<u32>)->Option<Seq<u8>> decreases cs.len() {
    if cs.len()==0 {Some(Seq::empty())} else {
        match (one(cs[0]),encode(rest(cs))) {(Some(h),Some(t))=>Some(h+t), _=>None}
    }
}
pub open spec fn decode(bs:Seq<u8>)->Option<Seq<u32>> decreases bs.len() {
    if bs.len()==0 {Some(Seq::empty())} else {
        match head(bs) {
            Some((c,n))=>if 0<n<=bs.len() {
                match decode(bs.subrange(n as int,bs.len() as int)) {Some(cs)=>Some(seq![c]+cs),None=>None}
            } else {None},
            None=>None,
        }
    }
}
pub proof fn stream_roundtrip(cs:Seq<u32>)
    ensures match encode(cs) {
        None=>!valid(cs), Some(bs)=>valid(cs) && encoded_len(cs)==bs.len() && decode(bs)==Some(cs),
    },
    decreases cs.len(),
{
    if cs.len()>0 {
        let c=cs[0]; let t=rest(cs);
        stream_roundtrip(t);
        if let Some(b)=encode(t) {
            consumes_own_prefix(c,b);
            if let Some(h)=one(c) {
                assert(h.len()==2 || h.len()==4);
                assert(seq![c]+t =~= cs);
                assert(decode(h+b)==Some(seq![c]+t));
            }
        }
    }
}
pub proof fn stream_canonical(bs:Seq<u8>)
    ensures match decode(bs) {
        None=>true, Some(cs)=>valid(cs) && encoded_len(cs)==bs.len() && encode(cs)==Some(bs),
    },
    decreases bs.len(),
{
    if bs.len()>0 {
        accepted_head(bs);
        if let Some((c,n))=head(bs) {
            let h=bs.subrange(0,n as int); let t=bs.subrange(n as int,bs.len() as int);
            stream_canonical(t);
            if let Some(cs)=decode(t) {
                assert(rest(seq![c]+cs) =~= cs); assert(h+t =~= bs);
                assert(encode(seq![c]+cs)==Some(h+t));
            }
        }
    }
}
} // verus!
