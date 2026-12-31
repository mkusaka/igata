//! Same slice contract as the accepted block, with one executable mutation per function.
mod w03_realloc_slots_witness;
use w03_realloc_slots_witness::all::*;
use w03_realloc_slots_witness::ranges;
use vstd::prelude::*;
verus! {
fn incorrect_alignment_operand(x:&mut [u64])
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
// BEGIN MUTANT 0
x[4]=(((x[5] as u32).wrapping_add((x[3] as u32).wrapping_sub(1u64 as u32) as u64 as u32) as u64&(0u64 as u32).wrapping_sub(x[2] as u32) as u64) as u32) as u64;
x[5]=(x[4] as u32).wrapping_add(x[3] as u32) as u64;
// END MUTANT 0
}

fn incorrect_mask_union(x:&mut [u64])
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
// BEGIN MUTANT 1
x[4]=(((x[5] as u32).wrapping_add((x[2] as u32).wrapping_sub(1u64 as u32) as u64 as u32) as u64|(0u64 as u32).wrapping_sub(x[2] as u32) as u64) as u32) as u64;
x[5]=(x[4] as u32).wrapping_add(x[3] as u32) as u64;
// END MUTANT 1
}

fn incorrect_next_slot(x:&mut [u64])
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
// BEGIN MUTANT 2
x[4]=(((x[5] as u32).wrapping_add((x[2] as u32).wrapping_sub(1u64 as u32) as u64 as u32) as u64&(0u64 as u32).wrapping_sub(x[2] as u32) as u64) as u32) as u64;
x[4]=(x[4] as u32).wrapping_add(x[3] as u32) as u64;
// END MUTANT 2
}
} // verus!
