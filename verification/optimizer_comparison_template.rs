//! Proof-only actual comparison selector fragments.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics as w;

verus! {

pub open spec fn admitted_comparison_tag(tag: u8) -> bool {
    0x46u8 <= tag <= 0x4fu8 || 0x51u8 <= tag <= 0x5au8
}

pub open spec fn comparison_instruction(tag: u8) -> w::Instr {
    match tag {
        0x46u8 => w::Instr::I32Eq,
        0x47u8 => w::Instr::I32Ne,
        0x48u8 => w::Instr::I32LtS,
        0x49u8 => w::Instr::I32LtU,
        0x4au8 => w::Instr::I32GtS,
        0x4bu8 => w::Instr::I32GtU,
        0x4cu8 => w::Instr::I32LeS,
        0x4du8 => w::Instr::I32LeU,
        0x4eu8 => w::Instr::I32GeS,
        0x4fu8 => w::Instr::I32GeU,
        0x51u8 => w::Instr::I64Eq,
        0x52u8 => w::Instr::I64Ne,
        0x53u8 => w::Instr::I64LtS,
        0x54u8 => w::Instr::I64LtU,
        0x55u8 => w::Instr::I64GtS,
        0x56u8 => w::Instr::I64GtU,
        0x57u8 => w::Instr::I64LeS,
        0x58u8 => w::Instr::I64LeU,
        0x59u8 => w::Instr::I64GeS,
        0x5au8 => w::Instr::I64GeU,
        _ => w::Instr::End,
    }
}

pub open spec fn source_comparison(tag: u8, left: u64, right: u64) -> Option<u32> {
    if 0x46u8 <= tag <= 0x4fu8 {
        w::i32_compare(comparison_instruction(tag), w::raw_slot_i32(left), w::raw_slot_i32(right))
    } else if 0x51u8 <= tag <= 0x5au8 {
        w::i64_compare(comparison_instruction(tag), left, right)
    } else { None }
}

// Explicit original-opcode mapping from the source relations rather
// than from the actual optimizer's table of offsets.
pub open spec fn mirrored_comparison_tag(tag: u8) -> u8 {
    match tag {
        0x48u8 => 0x4au8, 0x49u8 => 0x4bu8,
        0x4au8 => 0x48u8, 0x4bu8 => 0x49u8,
        0x4cu8 => 0x4eu8, 0x4du8 => 0x4fu8,
        0x4eu8 => 0x4cu8, 0x4fu8 => 0x4du8,
        0x53u8 => 0x55u8, 0x54u8 => 0x56u8,
        0x55u8 => 0x53u8, 0x56u8 => 0x54u8,
        0x57u8 => 0x59u8, 0x58u8 => 0x5au8,
        0x59u8 => 0x57u8, 0x5au8 => 0x58u8,
        _ => tag,
    }
}

pub open spec fn tag_from_offset(tag: u8, offset: u8) -> u8 {
    ((if tag < 0x51u8 { 0x46int } else { 0x51int }) + (offset as int)) as u8
}

pub proof fn lemma_source_comparison_swap(tag: u8, left: u64, right: u64)
    requires admitted_comparison_tag(tag),
    ensures source_comparison(tag, left, right)
        == source_comparison(mirrored_comparison_tag(tag), right, left),
{
}

// The source same-value branch has determined the result of comparing
// equal source operands. This cut proves the exact Boolean predicate; the
// surrounding u64::from(bool) is not justified by the pinned Verus library.
// Their equality and version of the pending slots
// remain assumptions of this cut, not proved compiler invariants.
fn same_comparison_predicate(tag: u8, Ghost(raw): Ghost<u64>) -> (result: bool)
    requires admitted_comparison_tag(tag),
    ensures source_comparison(tag, raw, raw) == Some(w::bool_i32(result)),
{
@DECODE@
    @SAME_CONSTANT@
}

// The comparison selector's mirrored-offset array is the exact
// executable expression in the branch where its literal is on the left.
fn comparison_mirrored_offset(tag: u8) -> (result: u8)
    requires admitted_comparison_tag(tag),
    ensures tag_from_offset(tag, result) == mirrored_comparison_tag(tag),
{
@DECODE@
    @MIRROR_TABLE@
}

pub fn verified_comparison_swap(tag: u8, Ghost(left): Ghost<u64>, Ghost(right): Ghost<u64>) -> (result: u8)
    requires admitted_comparison_tag(tag),
    ensures source_comparison(tag, left, right)
        == source_comparison(tag_from_offset(tag, result), right, left),
{
    let result = comparison_mirrored_offset(tag);
    proof { lemma_source_comparison_swap(tag, left, right); }
    result
}

}
