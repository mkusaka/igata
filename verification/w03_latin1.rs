//! Old Latin-1 per-byte scalar conversion vs the later ASCII bypass and UTF-8 materialization.
#[path="w03_utf8_text.rs"] pub mod strict;
use vstd::prelude::*;
verus! {
pub open spec fn chars(bs:Seq<u8>)->Seq<u32> decreases bs.len() {
    if bs.len()==0 {Seq::empty()} else {seq![bs[0] as u32]+chars(strict::tail(bs))}
}
pub open spec fn high_count(bs:Seq<u8>)->nat decreases bs.len() {
    if bs.len()==0 {0} else { (if bs[0]<128 {0nat}else{1nat}) + high_count(strict::tail(bs)) }
}
pub open spec fn ascii(bs:Seq<u8>)->bool decreases bs.len() {
    bs.len()==0 || (bs[0]<128 && ascii(strict::tail(bs)))
}
// Direct byte-level conversion independent of the general Unicode encoder's width rules.
pub open spec fn encode_byte(b:u8)->Seq<u8> {
    if b<128 {seq![b]} else if b<192 {seq![194u8,b]} else {seq![195u8,b.wrapping_sub(64)]}
}
pub open spec fn transcode(bs:Seq<u8>)->Seq<u8> decreases bs.len() {
    if bs.len()==0 {Seq::empty()} else {encode_byte(bs[0])+transcode(strict::tail(bs))}
}
pub open spec fn optimized(bs:Seq<u8>)->Seq<u8> {if ascii(bs) {bs} else {transcode(bs)}}
pub proof fn one(b:u8)
    ensures strict::scalar_spec::encode(b as u32)==Some(encode_byte(b)),
        encode_byte(b).len()==(if b<128 {1nat} else {2nat}),
{
    let c=b as u32;
    assert(strict::scalar_spec::scalar(c));
    if b>=128 {
        assert(strict::scalar_spec::width(c)==2);
        let h=0xc0u8 | (((c >> 6u32) as u8));
        let l=0x80u8 | (((c >> 0u32) as u8) & 0x3fu8);
        assert(h==(if b<192 {194u8}else{195u8})) by(bit_vector)
            requires b>=128,c==b as u32,h==(0xc0u8 | ((c>>6u32) as u8));
        assert(l==(if b<192 {b}else{b.wrapping_sub(64)})) by(bit_vector)
            requires b>=128,c==b as u32,l==(0x80u8 | (((c>>0u32) as u8)&0x3fu8));
        assert(encode_byte(b) =~= seq![h,l]);
        assert(strict::scalar_spec::encode(c)==Some(seq![h,l]));
    } else {
        assert(strict::scalar_spec::width(c)==1);
        assert(strict::scalar_spec::encode(c)==Some(seq![b]));
    }
}
pub proof fn old_and_new(bs:Seq<u8>)
    ensures strict::valid_text(chars(bs)), chars(bs).len()==bs.len(),
        forall|i:int| 0<=i<bs.len() ==> #[trigger] chars(bs)[i]==bs[i] as u32,
        strict::encode_text(chars(bs))==Some(transcode(bs)),
        transcode(bs).len()==bs.len()+high_count(bs),
        ascii(bs)==(high_count(bs)==0), ascii(bs)==(transcode(bs)==bs),
        optimized(bs)==transcode(bs), strict::decode_text(optimized(bs))==Some(chars(bs)),
    decreases bs.len(),
{
    if bs.len()>0 {
        let t=strict::tail(bs); let b=bs[0];old_and_new(t);one(b);
        assert(strict::tail(chars(bs)) =~= chars(t));
        assert(seq![b]+t =~= bs);
        assert(transcode(bs).len()==bs.len()+high_count(bs));
        assert(ascii(bs)==(high_count(bs)==0));
        if ascii(bs) {
            assert(b<128 && ascii(t)); assert(transcode(t)==t);
            assert(encode_byte(b)==seq![b]);
            assert(transcode(bs) =~= bs);
        } else { assert(transcode(bs).len()>bs.len()); }
        assert forall|i:int| 0<=i<bs.len() implies #[trigger] chars(bs)[i]==bs[i] as u32 by {
            if i>0 {assert(chars(bs)[i]==chars(t)[i-1]);assert(t[i-1]==bs[i]);}
        }
    } else {
        assert(bs =~= Seq::<u8>::empty());
        assert(transcode(bs)==bs && ascii(bs));
    }
    assert(ascii(bs)==(transcode(bs)==bs));
    strict::text_roundtrip(chars(bs));
}
} // verus!
