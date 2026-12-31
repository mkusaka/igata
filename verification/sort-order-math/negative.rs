use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_weight_direction()
    ensures sorted(seq![(1int,1nat),(0int,2nat)])
{
    let s=seq![(1int,1nat),(0int,2nat)];
    if sorted(s) { assert(ordered_pair(s,0,1)); }
}
pub proof fn wrong_equal_weight_ordinal_tie()
    ensures sorted(seq![(2int,7nat),(1int,7nat)])
{
    let s=seq![(2int,7nat),(1int,7nat)];
    if sorted(s) { assert(ordered_pair(s,0,1)); }
}
pub proof fn wrong_duplicate_ordinal()
    ensures sorted(seq![(0int,4nat),(0int,4nat)])
{
    let s=seq![(0int,4nat),(0int,4nat)];
    if sorted(s) { assert(ordered_pair(s,0,1)); }
}
pub proof fn wrong_missing_member()
    ensures same_members(seq![(0int,4nat),(1int,3nat)],seq![(0int,4nat),(2int,3nat)])
{
    let a=seq![(0int,4nat),(1int,3nat)];
    let b=seq![(0int,4nat),(2int,3nat)];
    lemma_member(a,1);
    if same_members(a,b) {
        assert(member(b,a[1]));
        let j=choose|j:int| 0<=j<b.len() && b[j]==a[1];
        assert(j==0 || j==1);
    }
}
pub proof fn wrong_invalid_weight()
    ensures valid_jobs(seq![(0int,8nat)],seq![7nat])
{
    let s=seq![(0int,8nat)];let w=seq![7nat];
    if valid_jobs(s,w) { assert(valid_job(s[0],w)); }
}
} // verus
