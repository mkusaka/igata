//! Even-length UTF-16LE byte inputs; source-anchored model of the chunk/tail ASCII predicate.
#[path="w03_utf16le_stream.rs"] pub mod utf;
use vstd::prelude::*;
verus! {
pub open spec fn pack(a:u16,b:u16,c:u16,d:u16)->u64 {
    (a as u64) | ((b as u64)<<16u64) | ((c as u64)<<32u64) | ((d as u64)<<48u64)
}
pub open spec fn mask(x:u64)->bool { x & 0xff80_ff80_ff80_ff80u64 == 0 }
pub proof fn mask_lanes(a:u16,b:u16,c:u16,d:u16)
    ensures mask(pack(a,b,c,d)) == (a<128 && b<128 && c<128 && d<128),
{
    assert((((a as u64) | ((b as u64)<<16u64) | ((c as u64)<<32u64) | ((d as u64)<<48u64))
            & 0xff80_ff80_ff80_ff80u64 == 0) == (a<128u16 && b<128u16 && c<128u16 && d<128u16)) by(bit_vector);
}
pub open spec fn dropb(s:Seq<u8>,i:nat)->Seq<u8> recommends i<=s.len() {s.subrange(i as int,s.len() as int)}
pub open spec fn at(s:Seq<u8>,i:nat)->u16 {match utf::word(s,i) {Some(x)=>x,None=>0}}
pub open spec fn pairs(s:Seq<u8>)->bool decreases s.len() {
    if s.len()==0 {true} else if s.len()<2 {false} else {at(s,0)<128 && pairs(dropb(s,2))}
}
pub open spec fn fast(s:Seq<u8>)->bool decreases s.len() {
    if s.len()<8 {pairs(s)} else {
        mask(pack(at(s,0),at(s,2),at(s,4),at(s,6))) && fast(dropb(s,8))
    }
}
pub proof fn blocks(s:Seq<u8>)
    ensures fast(s)==pairs(s),
    decreases s.len(),
{
    if s.len()>=8 {
        let t=dropb(s,2);let u=dropb(s,4);let v=dropb(s,6);let w=dropb(s,8);
        assert(dropb(t,2) =~= u);assert(dropb(u,2) =~= v);assert(dropb(v,2) =~= w);
        assert(at(t,0)==at(s,2));assert(at(u,0)==at(s,4));assert(at(v,0)==at(s,6));
        mask_lanes(at(s,0),at(s,2),at(s,4),at(s,6));blocks(w);
        assert(pairs(v)==(at(v,0)<128 && pairs(w)));
        assert(pairs(u)==(at(u,0)<128 && pairs(v)));
        assert(pairs(t)==(at(t,0)<128 && pairs(u)));
        assert(pairs(s)==(at(s,0)<128 && pairs(t)));
    }
}
pub open spec fn lows(s:Seq<u8>)->Seq<u32> decreases s.len() {
    if s.len()<2 {Seq::empty()} else {seq![s[0] as u32]+lows(dropb(s,2))}
}
pub proof fn chars(s:Seq<u8>)
    requires pairs(s),
    ensures s.len()%2==0, utf::decode(s)==Some(lows(s)), lows(s).len()*2==s.len(),
        forall|i:int| 0<=i<lows(s).len() ==> #[trigger] lows(s)[i]<128,
    decreases s.len(),
{
    if s.len()>0 {
        let t=dropb(s,2);chars(t);
        assert(utf::word(s,0).is_some());
        assert(0<=s[0] as int+256*s[1] as int<=65535);
        assert(s[1]==0 && s[0]<128);
        assert(utf::head(s)==Some((s[0] as u32,2nat)));
        assert forall|i:int| 0<=i<lows(s).len() implies #[trigger] lows(s)[i]<128 by {
            if i>0 {assert(lows(s)[i]==lows(t)[i-1]);}
        }
    }
}
pub proof fn shortcut(s:Seq<u8>)
    requires s.len()%2==0,
    ensures fast(s)==pairs(s), fast(s) ==> utf::decode(s)==Some(lows(s)),
    {blocks(s);if fast(s) {chars(s);}}
} // verus!
