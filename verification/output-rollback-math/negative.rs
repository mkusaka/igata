use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_skip_newfile_removal()
    ensures rollback_attempt(seq![Some(9int)],seq![(0int,9int,None::<int>)],seq![false],1).0==seq![None::<int>]
{
    reveal_with_fuel(rollback_attempt,2);
}
pub proof fn wrong_backup_contents()
    ensures rollback_all(seq![Some(9int)],seq![(0int,9int,Some(2int))],1)==seq![Some(1int)]
{
    reveal_with_fuel(rollback_all,2);
}
pub proof fn wrong_missing_restore()
    ensures rollback_all(publish_prefix(witness_old(),witness_changes(),2),witness_changes(),1)==witness_old()
{
    lemma_nonvacuous();
    reveal_with_fuel(rollback_all,2);
}
pub proof fn wrong_incomplete_success()
    ensures !rollback_attempt(seq![Some(9int)],seq![(0int,9int,None::<int>)],seq![false],1).1
{
    lemma_failed_rollback_keeps_stage(seq![Some(9int)],seq![(0int,9int,None::<int>)],seq![false],1,0);
}
} // verus
