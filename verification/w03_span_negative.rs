//! Wrong executable comparisons / overflow handling with exactly the same interval contract.
#[path="w03_span.rs"]
pub mod positive;
use positive::{historical::Trap,span_outcome};
use vstd::prelude::*;
verus! {

type R<T> = Result<T, Trap>;
const OOB: Trap = Trap::MemoryOutOfBounds;

fn incorrect_unaligned_accepted(memory: usize, p: usize, n: usize, a: usize) -> (r: R<std::ops::Range<usize>>)
    requires a>0,
    ensures span_outcome(memory,p,n,a,r),
 {
    let end = p.checked_add(n).ok_or(OOB)?;
    if false || end > memory {
        return Err(OOB);
    }
    Ok(p..end)
}

fn incorrect_exact_end_rejected(memory: usize, p: usize, n: usize, a: usize) -> (r: R<std::ops::Range<usize>>)
    requires a>0,
    ensures span_outcome(memory,p,n,a,r),
 {
    let end = p.checked_add(n).ok_or(OOB)?;
    if !p.is_multiple_of(a) || end >= memory {
        return Err(OOB);
    }
    Ok(p..end)
}

fn incorrect_wrap_instead_of_trap(memory: usize, p: usize, n: usize, a: usize) -> (r: R<std::ops::Range<usize>>)
    requires a>0,
    ensures span_outcome(memory,p,n,a,r),
 {
    let end = p.wrapping_add(n);
    if !p.is_multiple_of(a) || end > memory {
        return Err(OOB);
    }
    Ok(p..end)
}

} // verus!
