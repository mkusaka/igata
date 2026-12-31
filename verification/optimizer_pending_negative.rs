//! Counterexamples to omitting the explicit pending-expression invariants.
mod optimizer_pending;
use vstd::prelude::*;
use optimizer_pending::*;

verus! {

// A later expression cannot read an earlier pending destination as if
// it were the old snapshot value.
proof fn incorrect_accepts_pending_read_after_overwrite()
    ensures pending_sound(
        seq![Pending { dst: 0, term: literal_term(9u64) }, Pending { dst: 1, term: slot_term(0) }], 2),
{
    let pending = seq![Pending { dst: 0, term: literal_term(9u64) }, Pending { dst: 1, term: slot_term(0) }];
    assert(pending[0].dst == 0);
    assert(pending[1].term.reads.contains(0));
}

// Mutating the local before flushing an alias changes the captured
// source value from its old version to the new version.
proof fn incorrect_local_overwrite_before_flush_preserves_old_value()
    ensures flush_pending(seq![Pending { dst: 1, term: slot_term(0) }], seq![9u64, 0u64])[1] == 3u64,
{
    let pending = seq![Pending { dst: 1, term: slot_term(0) }];
    let slots = seq![9u64, 0u64];
    lemma_slot_term_sound(0, 2);
    assert(pending_sound(pending, 2));
    lemma_flush_snapshot(pending, slots);
}

// Even the exact same slot index can observe different versions when
// two snapshots disagree; the same-shape predicate is not sufficient.
proof fn incorrect_same_index_implies_equal_across_versions()
    ensures (slot_term(0).evaluate)(seq![3u64]) == (slot_term(0).evaluate)(seq![9u64]),
{
}

proof fn incorrect_binary_loses_right_read_dependency()
    ensures !binary_term(slot_term(0), word_term(1), |a: u64, b: u64| a ^ b).reads.contains(1),
{
}

}
