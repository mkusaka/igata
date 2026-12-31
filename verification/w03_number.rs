//! Historical emitted nested load::number under the explicit slice-size precondition.
#[path="w03_seed_frame.rs"] pub mod math;
use vstd::prelude::*;
verus! {
pub open spec fn padded(s:Seq<u8>) -> Seq<u8> {
    Seq::new(8,|i:int| if i<s.len() {s[i]} else {0u8})
}
pub open spec fn value(s:Seq<u8>) -> u64 {
    math::read64(padded(s),0)
}

pub proof fn conversion_bridge(s:Seq<u8>)
    requires s.len()==8,
    ensures vstd::bytes::spec_u64_from_le_bytes(s)==math::read64(s,0),
{
    use vstd::bytes::*;
    let w=spec_u64_from_le_bytes(s);
    lemma_auto_spec_u64_to_from_le_bytes();
    spec_u64_to_le_bytes_to_open(w);
    assert(spec_u64_to_le_bytes(w)==s);
        assert((w as u8) == ((w & 0xffu64) as u8)) by (bit_vector);
        assert(((w >> 8u64) as u8) == (((w >> 8u64) & 0xffu64) as u8)) by (bit_vector);
        assert(((w >> 16u64) as u8) == (((w >> 16u64) & 0xffu64) as u8)) by (bit_vector);
        assert(((w >> 24u64) as u8) == (((w >> 24u64) & 0xffu64) as u8)) by (bit_vector);
        assert(((w >> 32u64) as u8) == (((w >> 32u64) & 0xffu64) as u8)) by (bit_vector);
        assert(((w >> 40u64) as u8) == (((w >> 40u64) & 0xffu64) as u8)) by (bit_vector);
        assert(((w >> 48u64) as u8) == (((w >> 48u64) & 0xffu64) as u8)) by (bit_vector);
        assert(((w >> 56u64) as u8) == (((w >> 56u64) & 0xffu64) as u8)) by (bit_vector);
    assert(math::le(w) =~= spec_u64_to_le_bytes_open(w));
    math::roundtrip_word(w);
}
    fn number(bytes: &[u8]) -> (r: u64)
        requires bytes@.len()<=8,
        ensures r==value(bytes@),
 {
        let mut x = [0; 8];
        x[..bytes.len()].copy_from_slice(bytes);
        proof { conversion_bridge(x@); }
        u64::from_le_bytes(x)
    }
} // verus!
