//! Deliberately false state and trap claims, using the identical provider metadata.
extern crate igata_w03_debit_proof as provider;
use provider::{Trap,verified_debit};
use vstd::prelude::*;
verus! {
fn incorrect_failed_charge_resets_state(b:&mut usize)
    requires *old(b)==5,
    ensures *final(b)==0,
{
    let _r=verified_debit(b,6);
}
fn incorrect_failed_charge_is_overflow(b:&mut usize)->(r:Result<(),Trap>)
    requires *old(b)==5,
    ensures r matches Err(Trap::IntegerOverflow),
{
    verified_debit(b,6)
}
} // verus!
