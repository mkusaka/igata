//! Additional false temporal and cleanup properties. Not native evidence.
use vstd::prelude::*;
use crate::defs::*;
use crate::wait_protocol::*;

verus! {

proof fn incorrect_unfair_notification_guarantees_progress()
    ensures eventually(lift_state(|s: WaitState| returned(s)))
        .satisfied_by(stalled_wait_execution().suffix(2)),
{
    lemma_stalled_wait_execution();
}

proof fn incorrect_cancelled_ready_waiter_removes_another_waiter()
    ensures wait_step(after_notify(wait_step(example_registered(), WaitAction::OtherJoin).unwrap(), 3),
        WaitAction::Poll(TickObservation { owner_cancel_seen: true, request_cancel_seen: false,
            deadline_expired: false }, false)).unwrap().queue_len == 0,
{
    let s = after_notify(wait_step(example_registered(), WaitAction::OtherJoin).unwrap(), 3);
    let o = TickObservation { owner_cancel_seen: true, request_cancel_seen: false, deadline_expired: false };
    assert(wait_inv(s) && ready(s));
    lemma_poll_priority_and_cleanup(s, o, false);
}

proof fn incorrect_cancelled_unnotified_waiter_leaks_registration()
    ensures wait_step(example_registered(), WaitAction::Poll(TickObservation { owner_cancel_seen: false,
        request_cancel_seen: true, deadline_expired: false }, false)).unwrap().queue_len == 3,
{
    let s = example_registered();
    let o = TickObservation { owner_cancel_seen: false, request_cancel_seen: true, deadline_expired: false };
    assert(wait_inv(s));
    lemma_poll_priority_and_cleanup(s, o, false);
}

}
