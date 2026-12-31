use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_wrapping_end()
    ensures subtraction_gate(u64::MAX,u64::MAX,1u64)
{
}
pub proof fn wrong_only_offset_checked()
    ensures subtraction_gate(10u64,9u64,2u64)
{
}
pub proof fn wrong_truncated_prefix()
    ensures prefix_of(seq![7u8,8u8],seq![7u8])
{
}
pub proof fn wrong_mutated_same_length()
    ensures prefix_of(seq![7u8],seq![9u8])
{
}
pub proof fn wrong_worker_index_remap()
    ensures extend_only(seq![seq![7u8],seq![9u8]],seq![seq![9u8],seq![7u8]])
{
    let old=seq![seq![7u8],seq![9u8]];
    let new=seq![seq![9u8],seq![7u8]];
    assert(old[0][0]==7u8);
    assert(new[0][0]==9u8);
    if extend_only(old,new) {
        assert(stable_spool_index(old,new,0));
        lemma_retained_span(old[0],new[0],0,1);
        assert(old[0].subrange(0,1)[0]==old[0][0]);
        assert(new[0].subrange(0,1)[0]==new[0][0]);
        assert(old[0][0]==new[0][0]);
    }
}
pub proof fn wrong_noncontiguous_concat()
    ensures seq![7u8,8u8,9u8].subrange(0,1)+seq![7u8,8u8,9u8].subrange(2,3)
            == seq![7u8,8u8,9u8].subrange(0,3)
{
}
} // verus
