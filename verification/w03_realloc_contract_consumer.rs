//! Ordinary Cargo is unchanged; this is a distinct proof client of the generated overlay.
#[path="w03_realloc_contract.rs"] pub mod generated;
use vstd::prelude::*;
use generated::reference::wasm::{i32_add,i32_sub,i32_and};
verus! {
pub fn guarded(x:&mut [u64])->(used:bool)
    ensures if old(x)@.len()<6 {!used && final(x)@==old(x)@} else {used && generated::contract(old(x)@,final(x)@)},
{
    if x.len()<6 {false} else {generated::run(x);true}
}
pub fn known_case(x:&mut [u64])
    requires old(x)@.len()>=7,old(x)@[2]==4u64,old(x)@[3]==9u64,old(x)@[5]==256u64,
    ensures final(x)@[4]==256u64 && final(x)@[5]==265u64 && final(x)@[6]==old(x)@[6],
{
    generated::run(x);
    proof {
        assert(i32_sub(4u32,1u32)==3u32) by(compute_only);
        assert(i32_add(256u32,3u32)==259u32) by(compute_only);
        assert(i32_sub(0u32,4u32)==4294967292u32) by(compute_only);
        assert(i32_and(259u32,4294967292u32)==256u32) by(compute_only);
        assert(i32_add(256u32,9u32)==265u32) by(compute_only);
    }
}
} // verus!
