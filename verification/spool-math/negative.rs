use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_arrival_order()
    ensures seq![2u8,1u8] == reference_prefix(seq![seq![1u8],seq![2u8]],2)
{
    reveal_with_fuel(reference_prefix, 3);
}
pub proof fn wrong_duplicate_ordinal(ds:Seq<Descriptor>,refs:Seq<Seq<u8>>,sp:Seq<Seq<u8>>,o:int,j:int,k:int)
    requires has_ordinal(ds,o,j), has_ordinal(ds,o,k), j != k
    ensures valid(refs,sp,ds)
{
    lemma_duplicate_rejected(refs,sp,ds,o,j,k);
}
pub proof fn wrong_missing_ordinal(ds:Seq<Descriptor>,refs:Seq<Seq<u8>>,sp:Seq<Seq<u8>>,o:int)
    requires 0<=o<refs.len(), forall|j:int| !#[trigger] has_ordinal(ds,o,j)
    ensures valid(refs,sp,ds)
{
    lemma_missing_rejected(refs,sp,ds,o);
}
pub proof fn wrong_truncated_descriptor(ds:Seq<Descriptor>,refs:Seq<Seq<u8>>,sp:Seq<Seq<u8>>,j:int)
    requires 0 <= j < ds.len(), !in_bounds(sp,ds[j])
    ensures valid(refs,sp,ds)
{
    lemma_bad_range_rejected(refs,sp,ds,j);
}
pub proof fn wrong_offset_payload(ds:Seq<Descriptor>,refs:Seq<Seq<u8>>,sp:Seq<Seq<u8>>,j:int)
    requires 0<=j<ds.len(), 0<=ds[j].0<refs.len(),
             in_bounds(sp,ds[j]), payload(sp,ds[j]) != refs[ds[j].0]
    ensures valid(refs,sp,ds)
{
    lemma_wrong_payload_rejected(refs,sp,ds,j);
}
} // verus
