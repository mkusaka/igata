//! Common concrete anti-vacuity control. The separate general positive is unchanged.
#[path="w03_realloc_slots.rs"] pub mod all;
use all::*;
use vstd::prelude::*;
verus! {
pub proof fn ranges(a:u32,b:u32)
    ensures (a as u64 & b as u64)<=0xffff_ffffu64,
      (a as u64 | b as u64)<=0xffff_ffffu64,
{
    assert((a as u64 & b as u64)<=0xffff_ffffu64) by(bit_vector);
    assert((a as u64 | b as u64)<=0xffff_ffffu64) by(bit_vector);
}
pub fn control(x:&mut [u64])
    requires old(x)@.len()>5,
      old(x)@[2]==4u64,old(x)@[3]==9u64,old(x)@[5]==256u64,
    ensures slots(old(x)@,final(x)@),
{
    proof {arithmetic(x[5] as u32,x[2] as u32,x[3] as u32);
      mask32((x[5] as u32).wrapping_add((x[2] as u32).wrapping_sub(1)),0u32.wrapping_sub(x[2] as u32));}
    proof {
        let mask=0u32.wrapping_sub(x[2] as u32);
        ranges((x[5] as u32).wrapping_add((x[2] as u32).wrapping_sub(1)),mask);
        ranges((x[5] as u32).wrapping_add((x[3] as u32).wrapping_sub(1)),mask);
    }
// BEGIN EXACT 213 BYTES
x[4]=(((x[5] as u32).wrapping_add((x[2] as u32).wrapping_sub(1u64 as u32) as u64 as u32) as u64&(0u64 as u32).wrapping_sub(x[2] as u32) as u64) as u32) as u64;
x[5]=(x[4] as u32).wrapping_add(x[3] as u32) as u64;
// END EXACT 213 BYTES
}
proof fn exists_concrete_input() {
    let x=seq![0u64,0u64,4u64,9u64,0u64,256u64];
    assert(x.len()>5 && x[2]==4 && x[3]==9 && x[5]==256);
}
} // verus!
