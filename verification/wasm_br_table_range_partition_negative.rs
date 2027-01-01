#[path="wasm_br_table_range_partition.rs"] mod partition;
use partition::*;use vstd::prelude::*;
verus! {
// Fixed valid concrete witnesses; all four deliberately false postconditions.
proof fn incorrect_omit_inclusive_upper()
    ensures select(compact(seq![7u32,7u32,9u32],0,9u32),1,9u32)==9u32,
{ unsigned_selection(seq![7u32,7u32,9u32],1u32,9u32); }
proof fn incorrect_cross_default_gap()
    ensures select(compact(seq![7u32,9u32,7u32],0,9u32),1,9u32)==7u32,
{ unsigned_selection(seq![7u32,9u32,7u32],1u32,9u32); }
proof fn incorrect_out_of_bounds_reuses_last_arm()
    ensures select(compact(seq![7u32],0,9u32),1,9u32)==7u32,
{ unsigned_selection(seq![7u32],1u32,9u32); }
proof fn incorrect_unsigned_high_bit_wraps_into_first_arm()
    ensures select(compact(seq![7u32],0,9u32),0x8000_0000u32 as nat,9u32)==7u32,
{ unsigned_selection(seq![7u32],0x8000_0000u32,9u32); }
} // verus!
