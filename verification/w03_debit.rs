//! Exact historical component canonical work-budget helper, not instruction fuel.
use vstd::prelude::*;
verus! {

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trap {
    Unreachable,
    NullReference,
    ArrayOutOfBounds,
    InvalidReference,
    MemoryOutOfBounds,
    UnalignedAtomic,
    WaitOnUnsharedMemory,
    TableOutOfBounds,
    IntegerDivisionByZero,
    IntegerOverflow,
    InvalidConversionToInteger,
    IndirectCallTypeMismatch,
    UninitializedElement,
    StackOverflow,
    FuelExhausted,
    DeadlineExceeded,
    Cancelled,
    ResourceLimitExceeded,
    Exit(u32),
    UnknownImport,
    InvalidArguments,
    ComponentLocked,
    UnknownExport,
    UncaughtException(u32),
    InvalidException,
    HostException(u32),
}

type R<T> = Result<T, Trap>;
const LIMIT: Trap = Trap::ResourceLimitExceeded;

// The contract is independent of checked_sub, ok_or, and the internal LIMIT alias.
pub open spec fn debit_outcome(start:usize,cost:usize,end:usize,r:Result<(),Trap>)->bool {
    if cost<=start { r.is_ok() && end as int == start as int-cost as int }
    else {r matches Err(Trap::ResourceLimitExceeded) && end == start}
}

fn debit(budget: &mut usize, cost: usize) -> (r: R<()>)
    ensures debit_outcome(*old(budget),cost,*final(budget),r),
 {
    *budget = budget.checked_sub(cost).ok_or(LIMIT)?;
    Ok(())
}

// Sequential consumer examples: zero charge, full charge, then an insufficient charge.
fn boundary_calls() {
    let mut b=17usize;
    let r0=debit(&mut b,0); assert(r0.is_ok() && b==17);
    let r1=debit(&mut b,17); assert(r1.is_ok() && b==0);
    let r2=debit(&mut b,1); assert(r2 matches Err(Trap::ResourceLimitExceeded)); assert(b==0);
}

} // verus!
