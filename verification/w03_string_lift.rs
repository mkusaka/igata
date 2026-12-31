//! Normalized canonical string lift, after the fixed per-value charge and length decoding.
#[path="w03_utf16le_stream.rs"] pub mod utf;
#[path="w03_span.rs"] pub mod checked;
use checked::{span_outcome,historical::{debit_outcome,Trap}};
use vstd::prelude::*;
verus! {
pub enum Stage { SizeOob, ChargeLimit, BudgetLimit, RangeOob, BadText, Narrow(Seq<u8>), Wide(Seq<u32>) }
pub open spec fn size(n:usize,w:bool)->int { if w {2*n as int} else {n as int} }
pub open spec fn payload(bs:Seq<u8>,w:bool)->Stage {
    if !w {Stage::Narrow(bs)} else {match utf::decode(bs) {Some(cs)=>Stage::Wide(cs),None=>Stage::BadText}}
}
// Denotational priority, expressed in mathematical (non-wrapping) integers.
pub open spec fn model(m:Seq<u8>,p:usize,n:usize,w:bool,a:usize,b:usize)->(Stage,usize)
    recommends a>0, m.len()<=usize::MAX,
{
    let s=size(n,w); let k=2*s;
    if s>usize::MAX { (Stage::SizeOob,b) }
    else if k>usize::MAX { (Stage::ChargeLimit,b) }
    else if k>b { (Stage::BudgetLimit,b) }
    else {
        let rem=(b as int-k) as usize;
        if p as int % a as int != 0 || p as int+s>m.len() { (Stage::RangeOob,rem) }
        else {(payload(m.subrange(p as int,p as int+s),w),rem)}
    }
}
// Compose *arbitrary* helper observations satisfying their verified contracts. No
// native helper or Rust Unicode routine is called or axiomatically equated here.
pub proof fn combine(m:Seq<u8>,p:usize,n:usize,w:bool,a:usize,b:usize,
                     after:usize,pay:Result<(),Trap>,window:Result<std::ops::Range<usize>,Trap>)
    requires a>0, m.len()<=usize::MAX, size(n,w)<=usize::MAX, 2*size(n,w)<=usize::MAX,
        debit_outcome(b,(2*size(n,w)) as usize,after,pay),
        pay.is_ok() ==> span_outcome(m.len() as usize,p,size(n,w) as usize,a,window),
    ensures model(m,p,n,w,a,b).1==after,
        (pay matches Err(Trap::ResourceLimitExceeded)) ==> model(m,p,n,w,a,b).0==Stage::BudgetLimit,
        pay.is_ok() && (window matches Err(Trap::MemoryOutOfBounds)) ==> model(m,p,n,w,a,b).0==Stage::RangeOob,
        pay.is_ok() ==> match window {
            Ok(v)=>model(m,p,n,w,a,b).0==payload(m.subrange(v.start as int,v.end as int),w),
            Err(_)=>true,
        },
{}
pub proof fn wide_bytes(m:Seq<u8>,p:usize,n:usize,a:usize,b:usize)
    requires a>0, m.len()<=usize::MAX,
    ensures match model(m,p,n,true,a,b).0 {
        Stage::Wide(cs)=>utf::valid(cs) && utf::encode(cs)==Some(m.subrange(p as int,p as int+2*n as int))
            && model(m,p,n,true,a,b).1 as int==b as int-4*n as int,
        Stage::BadText=>utf::decode(m.subrange(p as int,p as int+2*n as int)).is_none()
            && model(m,p,n,true,a,b).1 as int==b as int-4*n as int,
        _=>true,
    },
{
    if p as int+2*n as int<=m.len() {
        utf::stream_canonical(m.subrange(p as int,p as int+2*n as int));
    }
}
} // verus!
