//! False claims about a nonempty concrete fill trace. The requests use valid memory32 instructions.
#[path="wasm_contiguous_fill.rs"] mod fill;
use fill::*;use fill::wasm::*;use vstd::prelude::*;
verus! {
proof fn incorrect_zero_count_skips_first_store()
    ensures eval_steps(f(),fr(0,1,0x1234,0,73,sample()),12)==Transition::Next(fr(12,1,0x1234,0,73,sample())),
{sample_facts();}
proof fn incorrect_partial_effect_is_rolled_back()
    ensures eval_steps(f(),fr(0,1,0x1234,0,73,sample()),15)==Transition::Trap(TrapKind::MemoryOutOfBounds,sample()),
{sample_facts();assert(sample().memories[0][1]==6u8);}
proof fn incorrect_high_byte_is_written()
    ensures filled(sample(),1,1,0x1234).memories[0][1]==0x12u8,
{sample_facts();}
proof fn incorrect_neighbor_is_overwritten()
    ensures filled(sample(),1,1,0x1234).memories[0][0]==0x34u8,
{sample_facts();}
proof fn incorrect_one_iteration_takes_backedge()
    ensures eval_steps(f(),fr(0,1,0x1234,1,73,sample()),12)==Transition::Next(fr(0,2,0x1234,0,73,filled(sample(),1,1,0x1234))),
{sample_facts();}
} // verus!
