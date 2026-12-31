//! A ghost-only result contract around exact bytes of a historical emitted helper.
//! The return binder and ensures clause are the only insertions in the executable function.
use vstd::prelude::*;
verus! {

pub open spec fn capacity(w:usize)->nat {
    if w==1 {256} else if w==2 {65536} else if w==4 {4294967296} else {0}
}
pub open spec fn variant_count_width(n:usize,w:usize)->bool {
    (w==1 || w==2 || w==4)
    && (n as nat<=4294967296 ==> n as nat<=capacity(w))
    && (n as nat>4294967296 ==> w==4)
    && (w>=2 ==> n as nat>capacity(1))
    && (w==4 ==> n as nat>capacity(2))
    && (forall|j:usize| (j==1 || j==2 || j==4) && j<w ==> n as nat>capacity(j))
}

fn discriminant(n: usize) -> (w: usize)
    ensures variant_count_width(n,w),
 {
    if n <= 256 {
        1
    } else if n <= 65536 {
        2
    } else {
        4
    }
}

// No host-width axiom: classify supported integer widths without changing the helper.
proof fn actual_width_profile() ensures usize::BITS==32 || usize::BITS==64 {}

fn checked_boundaries() {
    let a=discriminant(0);
    let b=discriminant(256);
    let c=discriminant(257);
    let d=discriminant(65536);
    let e=discriminant(65537);
    let f=discriminant(usize::MAX);
    assert(a==1); assert(b==1); assert(c==2);
    assert(d==2); assert(e==4); assert(usize::MAX>65536); assert(f==4);
}
} // verus!
