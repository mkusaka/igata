//! Deliberately failing proof control. Never used by normal Cargo.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

// The wrong lowering would add one to the raw chain's result.
// The independent Wasm interpreter returns the unmodified value 7;
// the false postcondition is unchanged and must be rejected. Reuse
// the independently verified chain theorem rather than unfolding the
// entire interpreter again in the intentionally failing obligation.
proof fn incorrect_add_one_lowering()
    ensures wasm_chain(7u32) == Some(8u32),
{
    hide(wasm_chain);
    hide(eval_steps);
    hide(wasm_step);
    lemma_chain_identity(7u32);
}

}
