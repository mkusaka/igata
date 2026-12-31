//! Independent deferred-expression snapshot/flush theorem.
//! This is a proof cut for the actual optimizer's necessary invariants,
//! not a proof that Expressions::emit maintains those invariants.
use vstd::prelude::*;

verus! {

pub ghost struct PureTerm {
    pub reads: Set<nat>,
    pub evaluate: spec_fn(Seq<u64>) -> u64,
}

pub ghost struct Pending {
    pub dst: nat,
    pub term: PureTerm,
}

pub open spec fn same_reads(reads: Set<nat>, a: Seq<u64>, b: Seq<u64>) -> bool {
    a.len() == b.len() && forall |i: nat| #[trigger] reads.contains(i)
        ==> i < a.len() && a[i as int] == b[i as int]
}

// Extensionality is an explicit proof obligation for any admitted pure
// expression, not an assumption that actual emitted Rust is pure.
pub open spec fn term_sound(term: PureTerm, slot_count: nat) -> bool {
    (forall |i: nat| #[trigger] term.reads.contains(i) ==> i < slot_count)
    && (forall |a: Seq<u64>, b: Seq<u64>| a.len() == slot_count && b.len() == slot_count
        && #[trigger] same_reads(term.reads, a, b)
        ==> (term.evaluate)(a) == (term.evaluate)(b))
}

pub open spec fn slot_term(index: nat) -> PureTerm {
    PureTerm { reads: Set::<nat>::empty().insert(index),
        evaluate: |slots: Seq<u64>| slots[index as int] }
}

pub open spec fn word_term(index: nat) -> PureTerm {
    PureTerm { reads: Set::<nat>::empty().insert(index),
        evaluate: |slots: Seq<u64>| slots[index as int] as u32 as u64 }
}

pub open spec fn literal_term(value: u64) -> PureTerm {
    PureTerm { reads: Set::<nat>::empty(), evaluate: |slots: Seq<u64>| value }
}

pub open spec fn binary_term(left: PureTerm, right: PureTerm, op: spec_fn(u64, u64) -> u64) -> PureTerm {
    PureTerm {
        reads: left.reads.union(right.reads),
        evaluate: |slots: Seq<u64>| op((left.evaluate)(slots), (right.evaluate)(slots)),
    }
}

pub proof fn lemma_slot_term_sound(index: nat, slot_count: nat)
    requires index < slot_count,
    ensures term_sound(slot_term(index), slot_count), term_sound(word_term(index), slot_count),
{
    let slot = slot_term(index);
    let word = word_term(index);
    assert(slot.reads == word.reads);
    assert forall |i: nat| #[trigger] slot.reads.contains(i) implies i < slot_count by {
        assert(i == index);
    }
    assert forall |a: Seq<u64>, b: Seq<u64>| a.len() == slot_count && b.len() == slot_count
        && #[trigger] same_reads(slot.reads, a, b)
        implies (slot.evaluate)(a) == (slot.evaluate)(b) && (word.evaluate)(a) == (word.evaluate)(b) by {
        assert(slot.reads.contains(index));
        assert(a[index as int] == b[index as int]);
    }
}

pub proof fn lemma_literal_term_sound(value: u64, slot_count: nat)
    ensures term_sound(literal_term(value), slot_count),
{
}

pub proof fn lemma_binary_term_sound(
    left: PureTerm, right: PureTerm, op: spec_fn(u64, u64) -> u64, slot_count: nat,
)
    requires term_sound(left, slot_count), term_sound(right, slot_count),
    ensures term_sound(binary_term(left, right, op), slot_count),
{
    let both = binary_term(left, right, op);
    assert forall |i: nat| #[trigger] both.reads.contains(i) implies i < slot_count by {
        assert(left.reads.contains(i) || right.reads.contains(i));
    }
    assert forall |a: Seq<u64>, b: Seq<u64>| a.len() == slot_count && b.len() == slot_count
        && #[trigger] same_reads(both.reads, a, b)
        implies (both.evaluate)(a) == (both.evaluate)(b) by {
        assert forall |i: nat| #[trigger] left.reads.contains(i) implies
            i < a.len() && a[i as int] == b[i as int] by {
            assert(both.reads.contains(i));
        }
        assert forall |i: nat| #[trigger] right.reads.contains(i) implies
            i < a.len() && a[i as int] == b[i as int] by {
            assert(both.reads.contains(i));
        }
        assert(same_reads(left.reads, a, b) && same_reads(right.reads, a, b));
        assert((left.evaluate)(a) == (left.evaluate)(b));
        assert((right.evaluate)(a) == (right.evaluate)(b));
    }
}

pub open spec fn pending_destination(pending: Seq<Pending>, d: nat) -> bool {
    exists |i: int| 0 <= i < pending.len() && #[trigger] pending[i].dst == d
}

// Entries are in materialization order. A later term must not read a
// register overwritten by an earlier pending assignment. Local writes
// have a separate flush-before-mutation precondition below.
pub open spec fn pending_sound(pending: Seq<Pending>, slot_count: nat) -> bool {
    (forall |i: int| 0 <= i < pending.len()
        ==> #[trigger] pending[i].dst < slot_count && term_sound(pending[i].term, slot_count))
    && (forall |i: int, j: int| #![trigger pending[i].dst, pending[j].term]
        0 <= i < j < pending.len()
        ==> pending[i].dst < pending[j].dst && !pending[j].term.reads.contains(pending[i].dst))
}

pub open spec fn flush_pending(pending: Seq<Pending>, slots: Seq<u64>) -> Seq<u64>
    decreases pending.len(),
{
    if pending.len() == 0 { slots }
    else {
        let head = pending[0];
        let tail = pending.subrange(1, pending.len() as int);
        flush_pending(tail, slots.update(head.dst as int, (head.term.evaluate)(slots)))
    }
}

proof fn lemma_pending_tail_sound(pending: Seq<Pending>, slot_count: nat)
    requires pending.len() > 0, pending_sound(pending, slot_count),
    ensures pending_sound(pending.subrange(1, pending.len() as int), slot_count),
{
    let tail = pending.subrange(1, pending.len() as int);
    assert forall |i: int| 0 <= i < tail.len()
        implies #[trigger] tail[i].dst < slot_count && term_sound(tail[i].term, slot_count) by {
        assert(tail[i] == pending[i + 1]);
        assert(pending[i + 1].dst < slot_count && term_sound(pending[i + 1].term, slot_count));
    }
    assert forall |i: int, j: int| #![trigger tail[i].dst, tail[j].term]
        0 <= i < j < tail.len()
        implies tail[i].dst < tail[j].dst && !tail[j].term.reads.contains(tail[i].dst) by {
        assert(tail[i] == pending[i + 1] && tail[j] == pending[j + 1]);
    }
}

proof fn lemma_no_read_overwrite(term: PureTerm, slots: Seq<u64>, dst: nat, value: u64)
    requires term_sound(term, slots.len()), dst < slots.len(), !term.reads.contains(dst),
    ensures (term.evaluate)(slots.update(dst as int, value)) == (term.evaluate)(slots),
{
    let updated = slots.update(dst as int, value);
    assert forall |i: nat| #[trigger] term.reads.contains(i)
        implies i < slots.len() && slots[i as int] == updated[i as int] by {
        assert(i != dst);
    }
    assert(same_reads(term.reads, slots, updated));
}

// General ordered-flush theorem: each written result equals evaluation
// against one common pre-flush snapshot; every untouched slot is equal.
// The read dependency and destination order invariants are explicit.
pub proof fn lemma_flush_snapshot(pending: Seq<Pending>, slots: Seq<u64>)
    requires pending_sound(pending, slots.len()),
    ensures
        flush_pending(pending, slots).len() == slots.len(),
        forall |i: int| 0 <= i < pending.len()
            ==> #[trigger] flush_pending(pending, slots)[pending[i].dst as int]
                == (pending[i].term.evaluate)(slots),
        forall |d: nat| d < slots.len() && !pending_destination(pending, d)
            ==> #[trigger] flush_pending(pending, slots)[d as int] == slots[d as int],
    decreases pending.len(),
{
    if pending.len() > 0 {
        let head = pending[0];
        let tail = pending.subrange(1, pending.len() as int);
        let after = slots.update(head.dst as int, (head.term.evaluate)(slots));
        let final_slots = flush_pending(pending, slots);
        lemma_pending_tail_sound(pending, slots.len());
        assert(after.len() == slots.len());
        lemma_flush_snapshot(tail, after);
        assert(final_slots == flush_pending(tail, after));
        assert forall |j: int| 0 <= j < tail.len()
            implies #[trigger] tail[j].dst != head.dst by {
            assert(tail[j] == pending[j + 1]);
            assert(pending[0].dst < pending[j + 1].dst);
        }
        assert(!pending_destination(tail, head.dst));
        assert forall |i: int| 0 <= i < pending.len()
            implies #[trigger] final_slots[pending[i].dst as int] == (pending[i].term.evaluate)(slots) by {
            if i == 0 {
                assert(final_slots[head.dst as int] == after[head.dst as int]);
                assert(after[head.dst as int] == (head.term.evaluate)(slots));
            } else {
                let j = i - 1;
                assert(tail[j] == pending[i]);
                assert(!pending[i].term.reads.contains(head.dst));
                lemma_no_read_overwrite(pending[i].term, slots, head.dst, (head.term.evaluate)(slots));
                assert(final_slots[pending[i].dst as int] == (tail[j].term.evaluate)(after));
            }
        }
        assert forall |d: nat| d < slots.len() && !pending_destination(pending, d)
            implies #[trigger] final_slots[d as int] == slots[d as int] by {
            assert(d != head.dst);
            assert forall |j: int| 0 <= j < tail.len() implies #[trigger] tail[j].dst != d by {
                assert(tail[j] == pending[j + 1]);
            }
            assert(!pending_destination(tail, d));
            assert(final_slots[d as int] == after[d as int]);
            assert(after[d as int] == slots[d as int]);
        }
    }
}

pub open spec fn reads_untouched_by_pending(term: PureTerm, pending: Seq<Pending>) -> bool {
    forall |i: nat| #[trigger] term.reads.contains(i) ==> !pending_destination(pending, i)
}

pub open spec fn flush_then_local_write(
    pending: Seq<Pending>, slots: Seq<u64>, local: nat, right: PureTerm,
) -> Seq<u64> {
    let flushed = flush_pending(pending, slots);
    flushed.update(local as int, (right.evaluate)(flushed))
}

// LocalSet and LocalTee remove their right-side term, flush outstanding
// pending entries, then write the local. The proof uses the precondition
// that the removed right-side expression reads no pending destination.
pub proof fn lemma_flush_then_local_write(
    pending: Seq<Pending>, slots: Seq<u64>, local: nat, right: PureTerm,
)
    requires pending_sound(pending, slots.len()), local < slots.len(), !pending_destination(pending, local),
        term_sound(right, slots.len()), reads_untouched_by_pending(right, pending),
    ensures
        flush_then_local_write(pending, slots, local, right).len() == slots.len(),
        flush_then_local_write(pending, slots, local, right)[local as int] == (right.evaluate)(slots),
        forall |i: int| 0 <= i < pending.len()
            ==> #[trigger] flush_then_local_write(pending, slots, local, right)[pending[i].dst as int]
                == (pending[i].term.evaluate)(slots),
        forall |d: nat| d < slots.len() && d != local && !pending_destination(pending, d)
            ==> #[trigger] flush_then_local_write(pending, slots, local, right)[d as int] == slots[d as int],
{
    lemma_flush_snapshot(pending, slots);
    let flushed = flush_pending(pending, slots);
    assert forall |i: nat| #[trigger] right.reads.contains(i)
        implies i < slots.len() && slots[i as int] == flushed[i as int] by {
        assert(!pending_destination(pending, i));
    }
    assert(same_reads(right.reads, slots, flushed));
    assert((right.evaluate)(slots) == (right.evaluate)(flushed));
    let final_slots = flush_then_local_write(pending, slots, local, right);
    assert forall |i: int| 0 <= i < pending.len()
        implies #[trigger] final_slots[pending[i].dst as int] == (pending[i].term.evaluate)(slots) by {
        assert(pending[i].dst != local);
    }
    assert forall |d: nat| d < slots.len() && d != local && !pending_destination(pending, d)
        implies #[trigger] final_slots[d as int] == slots[d as int] by {}
}

// A local.tee result may be represented by a pending read of the just
// updated local. Flushing it before the next local write preserves that
// earlier version in its materialized stack result.
pub proof fn lemma_tee_alias_before_later_write(old: u64, new: u64)
    ensures flush_then_local_write(
        seq![Pending { dst: 1, term: slot_term(0) }], seq![old, 0u64], 0, literal_term(new)
    ) == seq![new, old],
{
    let slots = seq![old, 0u64];
    let pending = seq![Pending { dst: 1, term: slot_term(0) }];
    let rhs = literal_term(new);
    lemma_slot_term_sound(0, 2);
    lemma_literal_term_sound(new, 2);
    assert(pending_sound(pending, 2));
    assert(!pending_destination(pending, 0));
    assert(reads_untouched_by_pending(rhs, pending));
    lemma_flush_then_local_write(pending, slots, 0, rhs);
    let final_slots = flush_then_local_write(pending, slots, 0, rhs);
    assert(final_slots[0] == new);
    assert(final_slots[1] == old);
    assert(final_slots =~= seq![new, old]);
}

// Pure unary and select expressions preserve declared dependencies.
// Select includes reads of all candidate and condition terms. This is
// deliberately an over-approximation; earlier guest effects must have
// been evaluated/materialized before a term can enter this model.
pub open spec fn unary_term(input: PureTerm, op: spec_fn(u64) -> u64) -> PureTerm {
    PureTerm { reads: input.reads, evaluate: |slots: Seq<u64>| op((input.evaluate)(slots)) }
}

pub open spec fn select_term(then_term: PureTerm, else_term: PureTerm, condition: PureTerm) -> PureTerm {
    PureTerm {
        reads: then_term.reads.union(else_term.reads).union(condition.reads),
        evaluate: |slots: Seq<u64>| if (condition.evaluate)(slots) as u32 != 0u32 {
            (then_term.evaluate)(slots)
        } else {
            (else_term.evaluate)(slots)
        },
    }
}

pub proof fn lemma_unary_term_sound(input: PureTerm, op: spec_fn(u64) -> u64, slot_count: nat)
    requires term_sound(input, slot_count),
    ensures term_sound(unary_term(input, op), slot_count),
{
    let result = unary_term(input, op);
    assert forall |a: Seq<u64>, b: Seq<u64>| a.len() == slot_count && b.len() == slot_count
        && #[trigger] same_reads(result.reads, a, b)
        implies (result.evaluate)(a) == (result.evaluate)(b) by {
        assert((input.evaluate)(a) == (input.evaluate)(b));
    }
}

pub proof fn lemma_select_term_sound(then_term: PureTerm, else_term: PureTerm, condition: PureTerm, slot_count: nat)
    requires term_sound(then_term, slot_count), term_sound(else_term, slot_count), term_sound(condition, slot_count),
    ensures term_sound(select_term(then_term, else_term, condition), slot_count),
{
    let result = select_term(then_term, else_term, condition);
    assert forall |i: nat| #[trigger] result.reads.contains(i) implies i < slot_count by {
        assert(then_term.reads.contains(i) || else_term.reads.contains(i) || condition.reads.contains(i));
    }
    assert forall |a: Seq<u64>, b: Seq<u64>| a.len() == slot_count && b.len() == slot_count
        && #[trigger] same_reads(result.reads, a, b)
        implies (result.evaluate)(a) == (result.evaluate)(b) by {
        assert forall |i: nat| #[trigger] then_term.reads.contains(i) implies
            i < a.len() && a[i as int] == b[i as int] by { assert(result.reads.contains(i)); }
        assert forall |i: nat| #[trigger] else_term.reads.contains(i) implies
            i < a.len() && a[i as int] == b[i as int] by { assert(result.reads.contains(i)); }
        assert forall |i: nat| #[trigger] condition.reads.contains(i) implies
            i < a.len() && a[i as int] == b[i as int] by { assert(result.reads.contains(i)); }
        assert(same_reads(then_term.reads, a, b) && same_reads(else_term.reads, a, b)
            && same_reads(condition.reads, a, b));
        assert((then_term.evaluate)(a) == (then_term.evaluate)(b));
        assert((else_term.evaluate)(a) == (else_term.evaluate)(b));
        assert((condition.evaluate)(a) == (condition.evaluate)(b));
    }
}

pub open spec fn pending_prefix(pending: Seq<Pending>) -> Seq<Pending> {
    if pending.len() == 0 { pending } else { pending.subrange(0, pending.len() as int - 1) }
}

// This gives the dependency premise required by a LocalSet/LocalTee
// after taking the last pending term. It connects the structural pop
// cut to the independent snapshot model under their correspondence.
pub proof fn lemma_pending_pop_sound(pending: Seq<Pending>, slot_count: nat)
    requires pending.len() > 0, pending_sound(pending, slot_count),
    ensures pending_sound(pending_prefix(pending), slot_count),
        term_sound(pending.last().term, slot_count),
        reads_untouched_by_pending(pending.last().term, pending_prefix(pending)),
        !pending_destination(pending_prefix(pending), pending.last().dst),
{
    let prefix = pending_prefix(pending);
    let top_index = pending.len() as int - 1;
    let top = pending[top_index];
    assert(0 <= top_index < pending.len());
    assert(pending.last() == top);
    assert(pending[top_index].dst < slot_count && term_sound(pending[top_index].term, slot_count));
    assert(term_sound(top.term, slot_count));
    assert forall |i: int| 0 <= i < prefix.len()
        implies #[trigger] prefix[i].dst < slot_count && term_sound(prefix[i].term, slot_count) by {
        assert(prefix[i] == pending[i]);
        assert(pending[i].dst < slot_count && term_sound(pending[i].term, slot_count));
    }
    assert forall |i: int, j: int| #![trigger prefix[i].dst, prefix[j].term]
        0 <= i < j < prefix.len()
        implies prefix[i].dst < prefix[j].dst && !prefix[j].term.reads.contains(prefix[i].dst) by {
        assert(prefix[i] == pending[i] && prefix[j] == pending[j]);
    }
    assert forall |i: int| 0 <= i < prefix.len()
        implies #[trigger] prefix[i].dst != top.dst by {
        assert(prefix[i] == pending[i]);
        assert(pending[i].dst < pending[top_index].dst);
    }
    assert(!pending_destination(prefix, top.dst));
    assert forall |d: nat| #[trigger] top.term.reads.contains(d)
        implies !pending_destination(prefix, d) by {
        assert forall |i: int| 0 <= i < prefix.len()
            implies #[trigger] prefix[i].dst != d by {
            assert(prefix[i] == pending[i]);
            assert(!pending[top_index].term.reads.contains(pending[i].dst));
        }
    }
}

pub proof fn lemma_local_write_after_pending_take(
    pending: Seq<Pending>, slots: Seq<u64>, local: nat,
)
    requires pending.len() > 0, pending_sound(pending, slots.len()), local < slots.len(),
        !pending_destination(pending, local),
    ensures flush_then_local_write(pending_prefix(pending), slots, local, pending.last().term)[local as int]
            == (pending.last().term.evaluate)(slots),
        forall |i: int| 0 <= i < pending_prefix(pending).len()
            ==> #[trigger] flush_then_local_write(pending_prefix(pending), slots, local, pending.last().term)
                [pending_prefix(pending)[i].dst as int] == (pending_prefix(pending)[i].term.evaluate)(slots),
{
    lemma_pending_pop_sound(pending, slots.len());
    let prefix = pending_prefix(pending);
    assert forall |i: int| 0 <= i < prefix.len() implies #[trigger] prefix[i].dst != local by {
        assert(prefix[i] == pending[i]);
    }
    assert(!pending_destination(prefix, local));
    lemma_flush_then_local_write(prefix, slots, local, pending.last().term);
}

// Abstract stack layout: deferred entries form a contiguous suffix of
// materialized slot numbers ending just below the current stack height.
// The actual compiler must preserve this invariant at its emit calls.
pub open spec fn pending_suffix_shape(pending: Seq<Pending>, height: nat) -> bool {
    pending.len() <= height && forall |i: int| 0 <= i < pending.len()
        ==> #[trigger] pending[i].dst == ((height as int) - (pending.len() as int) + i) as nat
}

pub proof fn lemma_suffix_pop(pending: Seq<Pending>, height: nat)
    requires pending_suffix_shape(pending, height), pending.len() > 0,
    ensures height > 0, pending.last().dst == (height - 1) as nat,
        pending_suffix_shape(pending_prefix(pending), (height - 1) as nat),
{
    let prefix = pending_prefix(pending);
    let i = pending.len() as int - 1;
    assert(pending.last() == pending[i]);
    assert(pending[i].dst == ((height as int) - (pending.len() as int) + i) as nat);
    assert forall |j: int| 0 <= j < prefix.len() implies #[trigger] prefix[j].dst
        == (((height - 1) as int) - (prefix.len() as int) + j) as nat by {
        assert(prefix[j] == pending[j]);
        assert(pending[j].dst == ((height as int) - (pending.len() as int) + j) as nat);
    }
}

pub proof fn lemma_suffix_push(pending: Seq<Pending>, height: nat, term: PureTerm)
    requires pending_suffix_shape(pending, height),
    ensures pending_suffix_shape(pending.push(Pending { dst: height, term }), height + 1),
{
    let after = pending.push(Pending { dst: height, term });
    assert forall |i: int| 0 <= i < after.len() implies #[trigger] after[i].dst
        == (((height + 1) as int) - (after.len() as int) + i) as nat by {
        if i < pending.len() {
            assert(after[i] == pending[i]);
            assert(pending[i].dst == ((height as int) - (pending.len() as int) + i) as nat);
        } else {
            assert(i == pending.len());
            assert(after[i].dst == height);
        }
    }
}

pub proof fn lemma_pending_push_sound(pending: Seq<Pending>, next: Pending, slot_count: nat)
    requires pending_sound(pending, slot_count), next.dst < slot_count, term_sound(next.term, slot_count),
        forall |i: int| 0 <= i < pending.len()
            ==> #[trigger] pending[i].dst < next.dst && !next.term.reads.contains(pending[i].dst),
    ensures pending_sound(pending.push(next), slot_count),
{
    let after = pending.push(next);
    assert forall |i: int| 0 <= i < after.len() implies
        #[trigger] after[i].dst < slot_count && term_sound(after[i].term, slot_count) by {
        if i < pending.len() {
            assert(after[i] == pending[i]);
            assert(pending[i].dst < slot_count && term_sound(pending[i].term, slot_count));
        } else {
            assert(after[i] == next);
        }
    }
    assert forall |i: int, j: int| #![trigger after[i].dst, after[j].term]
        0 <= i < j < after.len() implies after[i].dst < after[j].dst
            && !after[j].term.reads.contains(after[i].dst) by {
        assert(after[i] == pending[i]);
        if j < pending.len() {
            assert(after[j] == pending[j]);
        } else {
            assert(after[j] == next);
        }
    }
}

pub proof fn lemma_local_read_disjoint_suffix(pending: Seq<Pending>, height: nat, local: nat)
    requires pending_suffix_shape(pending, height), local < height - pending.len(),
    ensures reads_untouched_by_pending(slot_term(local), pending),
        reads_untouched_by_pending(word_term(local), pending),
{
    assert forall |i: int| 0 <= i < pending.len()
        implies #[trigger] pending[i].dst != local by {
        assert(pending[i].dst == ((height as int) - (pending.len() as int) + i) as nat);
    }
    assert(!pending_destination(pending, local));
    assert forall |d: nat| #[trigger] slot_term(local).reads.contains(d)
        implies !pending_destination(pending, d) by { assert(d == local); }
    assert(slot_term(local).reads == word_term(local).reads);
}

}
