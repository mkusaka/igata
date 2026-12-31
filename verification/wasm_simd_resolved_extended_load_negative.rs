//! Ten intentionally false resolved SIMD extending-load contracts, using
//! the admitted concrete selected-memory/sign/8-byte boundary proof.
#[path="wasm_simd_resolved_extended_load.rs"]
mod wasm_simd_resolved_extended_load;
use vstd::prelude::*;
use wasm_simd_resolved_extended_load::*;
use wasm_simd_resolved_extended_load::wasm_simd_mixed_typed_ref_steps::*;
use wasm_simd_resolved_extended_load::wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::*;
use wasm_simd_resolved_extended_load::wasm_simd_extended_load::wasm_simd_memory::wasm_simd_bytes as ext_bytes;
verus! {
proof fn incorrect_ext_uses_full_16byte_bound()
    ensures match resolved_extended_load_step(extended_witness(65528),extended_witness_arg(),1,true){ResolvedMixedMemStep::Trap(_,_,_)=>true,_=>false},
{lemma_extended_end_page_witness();}
proof fn incorrect_ext_signed_zero_extended()
    ensures match resolved_extended_load_step(extended_witness(65528),extended_witness_arg(),1,true){ResolvedMixedMemStep::Next(t)=>match t.frame.stack.last(){MixedMemValue::Vector(v)=>ext_bytes::lane_extract(v,2,0)==Some(0x80u64),_=>false},_=>false},
{lemma_extended_end_page_witness();}
proof fn incorrect_ext_uses_decoy_memory()
    ensures match resolved_extended_load_step(extended_witness(65528),extended_witness_arg(),1,true){ResolvedMixedMemStep::Next(t)=>match t.frame.stack.last(){MixedMemValue::Vector(v)=>ext_bytes::lane_extract(v,2,0)==Some(0u64),_=>false},_=>false},
{lemma_extended_end_page_witness();}
proof fn incorrect_ext_pc_not_advanced()
    ensures match resolved_extended_load_step(extended_witness(65528),extended_witness_arg(),1,true){ResolvedMixedMemStep::Next(t)=>t.frame.pc==extended_witness(65528).frame.pc,_=>false},
{lemma_extended_end_page_witness();}
proof fn incorrect_ext_ref_identity_lost()
    ensures match resolved_extended_load_step(extended_witness(65528),extended_witness_arg(),1,true){ResolvedMixedMemStep::Next(t)=>t.frame.stack[0]!=MixedMemValue::Opaque(extended_witness_ref()),_=>false},
{lemma_extended_end_page_witness();}
proof fn incorrect_ext_float_prefix_changed()
    ensures match resolved_extended_load_step(extended_witness(65528),extended_witness_arg(),1,true){ResolvedMixedMemStep::Next(t)=>t.frame.stack[1]!=MixedMemValue::Float32(0x7f80_0001u32),_=>false},
{lemma_extended_end_page_witness();}
proof fn incorrect_ext_mutates_full_store()
    ensures match resolved_extended_load_step(extended_witness(65528),extended_witness_arg(),1,true){ResolvedMixedMemStep::Next(t)=>t.frame.store!=extended_witness(65528).frame.store,_=>false},
{lemma_extended_end_page_witness();}
proof fn incorrect_ext_oob_succeeds()
    ensures match resolved_extended_load_step(extended_witness(65529),extended_witness_arg(),1,true){ResolvedMixedMemStep::Next(_)=>true,_=>false},
{lemma_extended_end_page_witness();}
proof fn incorrect_ext_oob_changes_store()
    ensures match resolved_extended_load_step(extended_witness(65529),extended_witness_arg(),1,true){ResolvedMixedMemStep::Trap(_,store,_)=>store!=extended_witness(65529).frame.store,_=>false},
{lemma_extended_end_page_witness();}
proof fn incorrect_ext_invalid_width_not_invalid()
    ensures match resolved_extended_load_step(extended_witness(65528),extended_witness_arg(),0,true){ResolvedMixedMemStep::Invalid=>false,_=>true},
{lemma_extended_end_page_witness();}
}
