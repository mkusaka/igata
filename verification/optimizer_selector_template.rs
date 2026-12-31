//! Proof-only overlay for exact fragments of src/lower/expressions.rs.
//! The executable bodies are inserted by verify_optimizer_selector.py.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics as w;

verus! {

pub ghost enum DivStatus {
    Success,
    Trap(w::TrapKind),
    Invalid,
}

pub open spec fn admitted_literal_divisor_tag(tag: u8) -> bool {
    0x6du8 <= tag <= 0x70u8 || 0x7fu8 <= tag <= 0x82u8
}

pub open spec fn literal_divisor_expected(tag: u8, n: u64) -> bool {
    if 0x6du8 <= tag <= 0x70u8 {
        let divisor = w::raw_slot_i32(n);
        divisor != 0u32 && !(tag == 0x6du8 && divisor == 0xffff_ffffu32)
    } else if 0x7fu8 <= tag <= 0x82u8 {
        n != 0u64 && !(tag == 0x7fu8 && n == 0xffff_ffff_ffff_ffffu64)
    } else { false }
}

pub open spec fn source_div_status(tag: u8, left: u64, right: u64) -> DivStatus {
    let op = match tag {
        0x6du8 => w::Instr::I32DivS,
        0x6eu8 => w::Instr::I32DivU,
        0x6fu8 => w::Instr::I32RemS,
        0x70u8 => w::Instr::I32RemU,
        0x7fu8 => w::Instr::I64DivS,
        0x80u8 => w::Instr::I64DivU,
        0x81u8 => w::Instr::I64RemS,
        0x82u8 => w::Instr::I64RemU,
        _ => w::Instr::End,
    };
    if 0x6du8 <= tag <= 0x70u8 {
        match w::i32_numeric_result(op, w::raw_slot_i32(left), w::raw_slot_i32(right)) {
            w::I32NumericResult::Value(_) => DivStatus::Success,
            w::I32NumericResult::Trap(kind) => DivStatus::Trap(kind),
            w::I32NumericResult::Invalid => DivStatus::Invalid,
        }
    } else if 0x7fu8 <= tag <= 0x82u8 {
        match w::i64_numeric_result(op, left, right) {
            w::I64NumericResult::Value(_) => DivStatus::Success,
            w::I64NumericResult::Trap(kind) => DivStatus::Trap(kind),
            w::I64NumericResult::Invalid => DivStatus::Invalid,
        }
    } else { DivStatus::Invalid }
}

pub proof fn lemma_literal_divisor_total(tag: u8, right: u64, left: u64)
    requires admitted_literal_divisor_tag(tag), literal_divisor_expected(tag, right),
    ensures source_div_status(tag, left, right) == DivStatus::Success,
{
    if tag <= 0x70u8 {
        let divisor = w::raw_slot_i32(right);
        assert(divisor != 0u32);
        assert(w::signed_i32(divisor) != 0);
    } else {
        assert(right != 0u64);
        assert(w::signed_i64(right) != 0);
    }
}

// A non-total literal divisor has a concrete witness. For zero the
// witness traps on division-by-zero; otherwise it is signed MIN / -1.
pub open spec fn trapping_left(tag: u8) -> u64 {
    if tag <= 0x70u8 { 0x8000_0000u64 } else { 0x8000_0000_0000_0000u64 }
}

pub proof fn lemma_rejected_literal_divisor_can_trap(tag: u8, right: u64)
    requires admitted_literal_divisor_tag(tag), !literal_divisor_expected(tag, right),
    ensures if tag <= 0x70u8 && w::raw_slot_i32(right) == 0u32
        || tag >= 0x7fu8 && right == 0u64
    {
        source_div_status(tag, trapping_left(tag), right) == DivStatus::Trap(w::TrapKind::IntegerDivisionByZero)
    } else {
        source_div_status(tag, trapping_left(tag), right) == DivStatus::Trap(w::TrapKind::IntegerOverflow)
    },
{
}

// The following function body is mechanically taken from the actual
// executable optimizer. The only inserted statements are erased proof
// statements justifying the independent low-word ABI interpretation.
fn safe_divisor(tag: u8, n: u64) -> (result: bool)
    requires admitted_literal_divisor_tag(tag),
    ensures result == literal_divisor_expected(tag, n),
@SAFE_DIVISOR_BODY@

pub fn verified_literal_divisor(tag: u8, n: u64) -> (result: bool)
    requires admitted_literal_divisor_tag(tag),
    ensures result ==> (forall |left: u64| #[trigger] source_div_status(tag, left, n) == DivStatus::Success),
        !result ==> source_div_status(tag, trapping_left(tag), n) is Trap,
{
    let result = safe_divisor(tag, n);
    proof {
        if result {
            assert forall |left: u64| #[trigger] source_div_status(tag, left, n) == DivStatus::Success by {
                lemma_literal_divisor_total(tag, n, left);
            }
        } else {
            lemma_rejected_literal_divisor_can_trap(tag, n);
        }
    }
    result
}


}
