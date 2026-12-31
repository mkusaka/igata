//! Deliberately false properties of the actual temporal model.
use vstd::prelude::*;
use crate::defs::*;
use crate::worker_protocol::*;

verus! {

proof fn incorrect_cancel_priority()
    ensures tick_result(0, 1, Observations { owner_cancel_seen: true,
        request_cancel_seen: false, deadline_expired: true }) == TickResult::DeadlineExceeded,
{
}

proof fn incorrect_cancelled_tick_debits()
    ensures tick_after(10, 1, Observations { owner_cancel_seen: false,
        request_cancel_seen: true, deadline_expired: false }) == 9,
{
}

proof fn incorrect_notify_before_publish()
    ensures worker_step(initial_state(10), WorkerAction::Notify) is Some,
{
}

proof fn incorrect_duplicate_publication()
    ensures worker_step(published_state(), WorkerAction::Publish) is Some,
{
}

proof fn incorrect_consume_before_publish()
    ensures worker_step(aborted_state(), WorkerAction::Consume) is Some,
{
}

proof fn incorrect_unconditional_notification_progress()
    ensures eventually(lift_state(|s: WorkerState| s.notified))
        .satisfied_by(stalled_execution().suffix(2)),
{
    lemma_stalled_execution();
}

}
