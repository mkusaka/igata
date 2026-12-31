//! Three executable mutations preserve the source contract, changing only one behavior each.
#[path="w03_debit.rs"]
pub mod positive;
use positive::{debit_outcome,Trap};
use vstd::prelude::*;
verus! {

type R<T> = Result<T, Trap>;
const LIMIT: Trap = Trap::ResourceLimitExceeded;

fn incorrect_free_debit(budget: &mut usize, cost: usize) -> (r: R<()>)
    ensures debit_outcome(*old(budget),cost,*final(budget),r),
 {
    *budget = budget.checked_sub(0).ok_or(LIMIT)?;
    Ok(())
}

fn incorrect_error_kind(budget: &mut usize, cost: usize) -> (r: R<()>)
    ensures debit_outcome(*old(budget),cost,*final(budget),r),
 {
    *budget = budget.checked_sub(cost).ok_or(Trap::IntegerOverflow)?;
    Ok(())
}

fn incorrect_error_writes_zero(budget: &mut usize, cost: usize) -> (r: R<()>)
    ensures debit_outcome(*old(budget),cost,*final(budget),r),
 {
    if cost > *budget { *budget = 0; }
    *budget = budget.checked_sub(cost).ok_or(LIMIT)?;
    Ok(())
}

} // verus!
