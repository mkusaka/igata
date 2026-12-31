use vstd::prelude::*;
mod positive;
use positive::*;
verus! {
pub proof fn wrong_arrival_first()
    ensures arrival_min(witness_arrivals(),4)==Some((2int,99int))
{
    lemma_nonvacuous();
}
pub proof fn wrong_highest_ordinal()
    ensures arrival_min(witness_arrivals(),4)==Some((3int,42int))
{
    lemma_nonvacuous();
}
pub proof fn wrong_missing_earlier(refs:Seq<Option<int>>,rows:Seq<Row>,o:int)
    requires 0<=o<refs.len(), forall|j:int| !#[trigger] has_ordinal(rows,o,j)
    ensures valid(refs,rows)
{
    lemma_missing_invalid(refs,rows,o);
}
pub proof fn wrong_diagnostic_token(refs:Seq<Option<int>>,rows:Seq<Row>,j:int)
    requires 0<=j<rows.len(),0<=rows[j].0<refs.len(),rows[j].1!=refs[rows[j].0]
    ensures valid(refs,rows)
{
    lemma_wrong_token_invalid(refs,rows,j);
}
} // verus
