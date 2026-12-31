//! Intentionally false generic fold claims on a concrete abstract witness.
#[path="generic_source_first_failure.rs"]
mod generic_source_first_failure;
use vstd::prelude::*;
use generic_source_first_failure::*;
verus! {
proof fn incorrect_generic_failure_index_is_local()
    ensures generic_run(toy_fold_function(),3,toy_fold_left()+toy_fold_right(),10)==(GenericRun::<nat,nat>::Failure{at:0,before:10,reason:9}),
{lemma_toy_fold_witness();}
proof fn incorrect_generic_failure_rolls_back_state()
    ensures generic_run(toy_fold_function(),3,toy_fold_left()+toy_fold_right(),10)==(GenericRun::<nat,nat>::Failure{at:11,before:3,reason:9}),
{lemma_toy_fold_witness();}
proof fn incorrect_generic_failure_changes_reason()
    ensures generic_run(toy_fold_function(),3,toy_fold_left()+toy_fold_right(),10)==(GenericRun::<nat,nat>::Failure{at:11,before:10,reason:0}),
{lemma_toy_fold_witness();}
proof fn incorrect_generic_failed_left_runs_suffix()
    ensures generic_run(toy_fold_function(),3,(toy_fold_left()+toy_fold_right())+toy_fold_suffix(),10)==GenericRun::<nat,nat>::Done(110),
{lemma_toy_fold_witness();}
proof fn incorrect_generic_completed_prefix_wrong_state()
    ensures generic_run(toy_fold_function(),3,toy_fold_left(),10)!=GenericRun::<nat,nat>::Done(10),
{lemma_toy_fold_witness();}
}
