//! Deliberately failing proof control. Never used by normal Cargo.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

// The wrong lowering would add one to the raw chain's result.
// The independent Wasm interpreter returns the unmodified value 7;
// this false postcondition must be rejected, not hidden or assumed.
proof fn incorrect_add_one_lowering()
    ensures wasm_chain(7u32) == Some(8u32),
{
    lemma_chain_identity(7u32);
}

}
