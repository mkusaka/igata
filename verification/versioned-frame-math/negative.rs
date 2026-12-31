use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_late_alias_read()
    ensures execute_region(example_frame(),example_ops(),(5,9,true)).0==seq![99u64,99u64,99u64]
{
    lemma_concrete();
}
pub proof fn wrong_missing_scratch()
    ensures execute_region(example_frame(),example_ops(),(5,9,true)).0==seq![99u64,99u64,0u64]
{
    lemma_concrete();
}
pub proof fn wrong_new_version_not_visible()
    ensures execute_region(example_frame(),example_ops(),(5,9,true)).0==seq![99u64,10u64,10u64]
{
    lemma_concrete();
}
pub proof fn wrong_upper_bits_preserved()
    ensures execute_region(high_frame(),high_ops(),(5,9,true)).0==seq![4294967296u64,2u64,4294967298u64]
{
    lemma_concrete();
}
pub proof fn wrong_old_immutable_version_overwritten()
    ensures versioned(example_frame(),example_ops(),example_ops().len()).0[0]==99u64
{
    lemma_concrete();
}
pub proof fn wrong_external_pc_changed()
    ensures execute_region(example_frame(),example_ops(),(5,9,true)).1==(5,10,true)
{
}
} // verus
