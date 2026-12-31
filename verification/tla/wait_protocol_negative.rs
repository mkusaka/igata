//! Deliberately wrong local wait-protocol properties.
use vstd::prelude::*;
use crate::wait_protocol::*;

verus! {

proof fn incorrect_notify_uses_full_u64_count()
    ensures notify_count(9, 0x1_0000_0000u64) == 9,
{
    lemma_notify_count_low32(initial_wait(9));
}

proof fn incorrect_notify_skips_fifo_prefix()
    ensures ready(after_notify(example_registered(), 2)),
{
    let s = example_registered();
    assert(wait_inv(s));
    lemma_notify_rank(s, 2);
}

proof fn incorrect_foreign_address_notifies()
    ensures ready(wait_step(example_registered(), WaitAction::NotifyOtherAddress).unwrap()),
{
    let s = example_registered();
    assert(wait_inv(s));
    lemma_notify_rank(s, 1);
}

proof fn incorrect_notify_before_registration_is_remembered()
    ensures ready(wait_step(after_notify(initial_wait(0), 1), WaitAction::Enter(clear_tick(), true, 1)).unwrap()),
{
    let s = after_notify(initial_wait(0), 1);
    assert(wait_inv(s));
    lemma_register_at_tail(s, clear_tick(), 1);
}

proof fn incorrect_zero_timeout_beats_mismatch()
    ensures entry_result(clear_tick(), false, 0) == Some(WaitResult::Timeout),
{
    lemma_entry_priority(clear_tick(), false, 0);
}

proof fn incorrect_mismatch_beats_entry_cancel()
    ensures entry_result(TickObservation { owner_cancel_seen: true, request_cancel_seen: false,
        deadline_expired: true }, false, 0) == Some(WaitResult::Mismatch),
{
    lemma_entry_priority(TickObservation { owner_cancel_seen: true, request_cancel_seen: false,
        deadline_expired: true }, false, 0);
}

proof fn incorrect_ready_beats_cancel()
    ensures poll_result(example_ready(), TickObservation { owner_cancel_seen: false,
        request_cancel_seen: true, deadline_expired: true }, false) == Some(WaitResult::Woken),
{
    let s = example_ready();
    let o = TickObservation { owner_cancel_seen: false, request_cancel_seen: true, deadline_expired: true };
    assert(wait_inv(s));
    lemma_poll_priority_and_cleanup(s, o, false);
}

proof fn incorrect_timeout_beats_ready()
    ensures poll_result(after_notify(wait_step(initial_wait(0), WaitAction::Enter(clear_tick(), true, 1)).unwrap(), 1),
        clear_tick(), true) == Some(WaitResult::Timeout),
{
    let s = after_notify(wait_step(initial_wait(0), WaitAction::Enter(clear_tick(), true, 1)).unwrap(), 1);
    assert(wait_inv(s) && ready(s));
    lemma_poll_priority_and_cleanup(s, clear_tick(), true);
}

proof fn incorrect_infinite_timeout_finishes_on_elapsed()
    ensures poll_result(example_registered(), clear_tick(), true) == Some(WaitResult::Timeout),
{
    let s = example_registered();
    assert(wait_inv(s));
    lemma_poll_priority_and_cleanup(s, clear_tick(), true);
}

proof fn incorrect_finite_timeout_leaves_stale_registration()
    ensures wait_step(wait_step(initial_wait(2), WaitAction::Enter(clear_tick(), true, 1)).unwrap(),
        WaitAction::Poll(clear_tick(), true)).unwrap().queue_len == 3,
{
    let s = wait_step(initial_wait(2), WaitAction::Enter(clear_tick(), true, 1)).unwrap();
    assert(wait_inv(s));
    lemma_poll_priority_and_cleanup(s, clear_tick(), true);
}

}
