//! Independent mathematical memory32 (pointer, byte-length) string descriptor and payload frame.
//! The input bytes are supplied, not obtained by calling an encoder or allocator.
#[path = "w03_seed_frame.rs"]
pub mod seed_spec;
use seed_spec::{le, read64, roundtrip_word};
use vstd::prelude::*;
verus! {

pub open spec fn outside(i: int, p: int, n: nat) -> bool { i < p || p+n <= i }

pub open spec fn valid_view(m: Seq<u8>, d: int, ptr: u32, b: Seq<u8>) -> bool {
    let p = ptr as int;
    m.len() <= 4294967296 && 0 <= d && d % 4 == 0 && d+8 <= m.len()
        && b.len() < 4294967296 && p+b.len() <= m.len()
        && (b.len() == 0 || p+b.len() <= d || d+8 <= p)
}

pub open spec fn splice(m: Seq<u8>, p: int, b: Seq<u8>) -> Seq<u8>
    recommends 0 <= p, p+b.len() <= m.len(),
{
    m.subrange(0,p) + b + m.subrange(p+b.len(),m.len() as int)
}
proof fn splice_laws(m: Seq<u8>, p: int, b: Seq<u8>)
    requires 0 <= p, p+b.len() <= m.len(),
    ensures splice(m,p,b).len() == m.len(),
        splice(m,p,b).subrange(p,p+b.len()) == b,
        forall|i:int| 0 <= i < m.len() && outside(i,p,b.len()) ==>
            #[trigger] splice(m,p,b)[i] == m[i],
{
    let out = splice(m,p,b);
    assert(out.subrange(p,p+b.len()) =~= b);
    assert forall|i:int| 0 <= i < m.len() && outside(i,p,b.len())
        implies #[trigger] out[i] == m[i] by {
        if i < p { assert(m.subrange(0,p)[i] == m[i]); }
        else { assert(m.subrange(p+b.len(),m.len() as int)[i-p-b.len()] == m[i]); }
    }
}

pub open spec fn pair_word(ptr:u32, n:u32) -> u64 {
    (ptr as u64) | ((n as u64) << 32u64)
}

pub open spec fn projected_word(m: Seq<u8>, d:int) -> u64
    recommends 0 <= d, d+8 <= m.len(),
{
    read64(m.subrange(d,d+8), 0)
}

pub open spec fn projected_ptr(m: Seq<u8>, d:int) -> u32
    recommends 0 <= d, d+8 <= m.len(),
{
    projected_word(m,d) as u32
}
pub open spec fn projected_len(m: Seq<u8>, d:int) -> u32
    recommends 0 <= d, d+8 <= m.len(),
{
    (projected_word(m,d) >> 32u64) as u32
}
pub open spec fn put_string(m: Seq<u8>, d:int, ptr:u32, b:Seq<u8>) -> Seq<u8>
    recommends valid_view(m,d,ptr,b),
{
    splice(splice(m,ptr as int,b),d,le(pair_word(ptr,b.len() as u32)))
}

proof fn unpack_pair(ptr:u32, n:u32)
    ensures pair_word(ptr,n) as u32 == ptr,
        (pair_word(ptr,n) >> 32u64) as u32 == n,
{
    assert((((ptr as u64) | ((n as u64) << 32u64)) as u32) == ptr) by(bit_vector);
    assert(((((ptr as u64) | ((n as u64) << 32u64)) >> 32u64) as u32) == n) by(bit_vector);
}

// The descriptor is two u32 words, so the constraint is align=4, not align=8.
pub proof fn string_frame(m:Seq<u8>, d:int, ptr:u32, b:Seq<u8>)
    requires valid_view(m,d,ptr,b),
    ensures
        put_string(m,d,ptr,b).len() == m.len(),
        put_string(m,d,ptr,b).subrange(d,d+8) == le(pair_word(ptr,b.len() as u32)),
        projected_ptr(put_string(m,d,ptr,b),d) == ptr,
        projected_len(put_string(m,d,ptr,b),d) as int == b.len(),
        put_string(m,d,ptr,b).subrange(ptr as int,ptr as int+b.len()) == b,
        forall|i:int| 0 <= i < m.len() && outside(i,d,8) && outside(i,ptr as int,b.len()) ==>
            #[trigger] put_string(m,d,ptr,b)[i] == m[i],
{
    let p = ptr as int;
    let n = b.len() as u32;
    let desc = le(pair_word(ptr,n));
    let stage = splice(m,p,b);
    let out = put_string(m,d,ptr,b);
    roundtrip_word(pair_word(ptr,n));
    unpack_pair(ptr,n);
    splice_laws(m,p,b);
    splice_laws(stage,d,desc);
    assert(out.subrange(d,d+8) == desc);
    assert(n as int == b.len());
    assert forall|j:int| 0 <= j < b.len()
        implies #[trigger] out.subrange(p,p+b.len())[j] == b[j] by {
        assert(outside(p+j,d,8));
        assert(out[p+j] == stage[p+j]);
        assert(stage.subrange(p,p+b.len())[j] == stage[p+j]);
    }
    assert(out.subrange(p,p+b.len()) =~= b);
    assert forall|i:int| 0 <= i < m.len() && outside(i,d,8) && outside(i,p,b.len())
        implies #[trigger] out[i] == m[i] by {
        assert(out[i] == stage[i]); assert(stage[i] == m[i]);
    }
}

} // verus!
