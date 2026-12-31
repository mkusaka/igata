//! Explicitly false countdown-lowering controls.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

// A faulty loop that counts one extra trip violates the exact source result.
proof fn incorrect_countdown_off_by_one()
    ensures wasm_countdown(3u32) == Some(4u32),
{
    hide(wasm_countdown);
    hide(eval_steps);
    hide(wasm_step);
    lemma_wasm_countdown(3u32);
}

// A signed test for "counter > 0" incorrectly exits when its high bit is set.
proof fn incorrect_signed_countdown_guard()
    ensures wasm_countdown(0x8000_0000u32) == Some(0u32),
{
    hide(wasm_countdown);
    hide(eval_steps);
    lemma_wasm_countdown(0x8000_0000u32);
}

}
