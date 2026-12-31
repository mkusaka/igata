//! Invalid clients of the generated contract; no host runtime or Wasm dispatcher.
mod w03_realloc_contract_consumer;
use w03_realloc_contract_consumer::generated;
use vstd::prelude::*;
verus! {
fn incorrect_short_access(x:&mut [u64]) {
    generated::run(x);
}
fn incorrect_arithmetic(x:&mut [u64])
    requires old(x)@.len()>=6,old(x)@[2]==4u64,old(x)@[3]==9u64,old(x)@[5]==256u64,
    ensures final(x)@[5]==264u64,
{generated::run(x);}
fn incorrect_unrelated_slot_overwritten(x:&mut [u64])
    requires old(x)@.len()>=7,old(x)@[6]==13u64,
    ensures final(x)@[6]==42u64,
{generated::run(x);}
} // verus!
