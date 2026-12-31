//! Independent downstream proof consumer. It imports only the verified sidecar.
use vstd::prelude::*;
extern crate igata_chain_proof;
use igata_chain_proof::{Runtime, Step, Trap, verify_chain, model_store};

verus! {
pub fn consume_twice(rt: &mut Runtime, x: &mut [u64], hi: &mut [u64], base: usize, value: u32)
    -> (result: Result<Step, Trap>)
    requires old(x)@.len() == 3,
        old(x)@[0] == value as u64,
        old(rt).fuel >= 20,
    ensures
        result == Ok(Step::Return),
        final(x)@[0] == value as u64,
        final(rt).fuel == old(rt).fuel - 20,
        model_store(final(rt)) == model_store(old(rt)),
        final(hi)@ == old(hi)@,
{
    verify_chain(rt, x, hi, base)?;
    verify_chain(rt, x, hi, base)
}
}
