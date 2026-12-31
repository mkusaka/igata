//! Independent mathematical fragment of the WASI 0.2.3 configured seed result layout.
//! No runtime, compiler, full Component Model, or native API refinement is claimed.
use vstd::prelude::*;

verus! {

// Memory32 return pointer, two adjacent aligned little-endian u64 words.
// All address arithmetic below is mathematical, not wrapping.
pub open spec fn valid(m: Seq<u8>, p: int) -> bool {
    0 <= p && p % 8 == 0 && p + 16 <= m.len() && m.len() <= 4294967296
}

pub open spec fn le(w: u64) -> Seq<u8> {
    seq![w as u8, (w >> 8u64) as u8, (w >> 16u64) as u8, (w >> 24u64) as u8, (w >> 32u64) as u8, (w >> 40u64) as u8, (w >> 48u64) as u8, (w >> 56u64) as u8]
}

pub open spec fn read64(s: Seq<u8>, p: int) -> u64
    recommends 0 <= p && p + 8 <= s.len(),
{
    (s[p + 0] as u64) | ((s[p + 1] as u64) << 8u64) | ((s[p + 2] as u64) << 16u64) | ((s[p + 3] as u64) << 24u64) | ((s[p + 4] as u64) << 32u64) | ((s[p + 5] as u64) << 40u64) | ((s[p + 6] as u64) << 48u64) | ((s[p + 7] as u64) << 56u64)
}

// A value-level splice specification; no embedding host or allocation policy.
pub open spec fn put(m: Seq<u8>, p: int, fst: u64, snd: u64) -> Seq<u8>
    recommends valid(m, p),
{
    m.subrange(0, p) + le(fst) + le(snd) + m.subrange(p + 16, m.len() as int)
}

pub proof fn roundtrip_word(w: u64)
    ensures le(w).len() == 8, read64(le(w), 0) == w,
{
    assert((((w as u8) as u64) | ((((w >> 8u64) as u8) as u64) << 8u64) | ((((w >> 16u64) as u8) as u64) << 16u64) | ((((w >> 24u64) as u8) as u64) << 24u64) | ((((w >> 32u64) as u8) as u64) << 32u64) | ((((w >> 40u64) as u8) as u64) << 40u64) | ((((w >> 48u64) as u8) as u64) << 48u64) | ((((w >> 56u64) as u8) as u64) << 56u64)) == w) by (bit_vector);
}

proof fn read_window(s: Seq<u8>, p: int, w: u64)
    requires 0 <= p, p + 8 <= s.len(), s.subrange(p, p+8) == le(w),
    ensures read64(s, p) == w,
{
    roundtrip_word(w);
    assert(s[p + 0] == s.subrange(p, p+8)[0]);
    assert(s[p + 1] == s.subrange(p, p+8)[1]);
    assert(s[p + 2] == s.subrange(p, p+8)[2]);
    assert(s[p + 3] == s.subrange(p, p+8)[3]);
    assert(s[p + 4] == s.subrange(p, p+8)[4]);
    assert(s[p + 5] == s.subrange(p, p+8)[5]);
    assert(s[p + 6] == s.subrange(p, p+8)[6]);
    assert(s[p + 7] == s.subrange(p, p+8)[7]);
}

pub proof fn result_frame(m: Seq<u8>, p: int, fst: u64, snd: u64)
    requires valid(m, p),
    ensures
        put(m,p,fst,snd).len() == m.len(),
        put(m,p,fst,snd).subrange(p, p+8) == le(fst),
        put(m,p,fst,snd).subrange(p+8, p+16) == le(snd),
        read64(put(m,p,fst,snd), p) == fst,
        read64(put(m,p,fst,snd), p+8) == snd,
        forall|i: int| 0 <= i < m.len() && (i < p || i >= p+16) ==>
            #[trigger] put(m,p,fst,snd)[i] == m[i],
{
    let out = put(m,p,fst,snd);
    roundtrip_word(fst);
    roundtrip_word(snd);
    assert(out.len() == m.len());
    assert(out.subrange(p, p+8) =~= le(fst));
    assert(out.subrange(p+8, p+16) =~= le(snd));
    read_window(out, p, fst);
    read_window(out, p+8, snd);
    assert forall|i: int| 0 <= i < m.len() && (i < p || i >= p+16)
        implies #[trigger] out[i] == m[i] by {
        if i < p {
            assert(m.subrange(0, p)[i] == m[i]);
        } else {
            assert(m.subrange(p+16, m.len() as int)[i-p-16] == m[i]);
        }
    }
}

} // verus!
