//! This crate sees only the separately verified provider's imported metadata.
extern crate igata_w03_debit_proof as provider;
use provider::{Trap,verified_debit,classify};
use vstd::prelude::*;
verus! {
pub fn pay_twice(b:&mut usize,x:usize,y:usize)->(r:Result<(),Trap>)
    ensures
        if x>*old(b) {
            (r matches Err(Trap::ResourceLimitExceeded)) && *final(b)==*old(b)
        } else if x as int+y as int > *old(b) as int {
            (r matches Err(Trap::ResourceLimitExceeded)) && *final(b) as int==*old(b) as int-x as int
        } else {
            r.is_ok() && *final(b) as int==*old(b) as int-x as int-y as int
        },
{
    let before=*b;
    let a=verified_debit(b,x);
    proof { classify(before,x,*b,a); }
    a?;
    let middle=*b;
    let q=verified_debit(b,y);
    proof { classify(middle,y,*b,q); }
    q
}
} // verus!
