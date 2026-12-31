//! Exact historical component byte span on explicitly positive alignment.
#[path="w03_debit.rs"]
pub mod historical;
use historical::Trap;
use vstd::prelude::*;
verus! {

type R<T> = Result<T, Trap>;
const OOB: Trap = Trap::MemoryOutOfBounds;

pub open spec fn span_outcome(memory:usize,p:usize,n:usize,a:usize,r:Result<std::ops::Range<usize>,Trap>)->bool {
    if a==0 { false }
    else if p as int % a as int == 0 && p as int+n as int<=memory as int {
        match r {Ok(v)=>v.start==p && v.end as int==p as int+n as int, Err(_)=>false}
    } else {r matches Err(Trap::MemoryOutOfBounds)}
}

fn span(memory: usize, p: usize, n: usize, a: usize) -> (r: R<std::ops::Range<usize>>)
    requires a>0,
    ensures span_outcome(memory,p,n,a,r),
 {
    let end = p.checked_add(n).ok_or(OOB)?;
    if !p.is_multiple_of(a) || end > memory {
        return Err(OOB);
    }
    Ok(p..end)
}

} // verus!
