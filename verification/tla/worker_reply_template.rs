//! Proof-only projected Reply state. Actual source fragments are injected
//! exactly by verify_worker_reply.py; Mutex/Waker/native refinement is open.
use vstd::prelude::*;
use crate::worker_protocol::*;

verus! {

// Payload and waker identity tokens. Native Response and Waker values
// are intentionally not modeled or claimed to refine these tokens.
pub struct ReplyState {
    pub result: Option<u64>,
    pub waker: Option<u64>,
}

pub open spec fn reply_corresponds(state: &ReplyState, s: WorkerState) -> bool {
    (state.result.is_some() <==> s.phase == Phase::Published)
    && (state.waker.is_some() <==> s.waker_registered)
}

// Critical section of Reply::complete. Preconditions are the abstract
// single-owner Request phase and the projected-state relationship; no
// proof of the actual caller's lock/answered invariant is assumed.
pub fn publish_fragment(state: &mut ReplyState, value: u64, Ghost(s): Ghost<WorkerState>) -> (wake: Option<u64>)
    requires worker_invariant(s), s.phase == Phase::Settled, reply_corresponds(old(state), s),
    ensures final(state).result == Some(value) && final(state).waker == None::<u64>
        && wake == old(state).waker
        && reply_corresponds(final(state), worker_step(s, WorkerAction::Publish).unwrap())
        && (wake.is_some() <==> worker_step(s, WorkerAction::Publish).unwrap().wake_pending),
{
@PUBLISH_FRAGMENT@
}

// The same exact result.take expression occurs under the lock in both
// CallFuture::wait and ::poll. Returning Ready/drop mechanics are separate.
pub fn consume_fragment(state: &mut ReplyState, Ghost(s): Ghost<WorkerState>) -> (value: Option<u64>)
    requires worker_invariant(s), s.phase == Phase::Published, s.consumer_live,
        reply_corresponds(old(state), s),
    ensures value == old(state).result && value.is_some() && final(state).result == None::<u64>
        && final(state).waker == old(state).waker
        && reply_corresponds(final(state), worker_step(s, WorkerAction::Consume).unwrap()),
{
    @CONSUME_FRAGMENT@
}

// The actual poll waker.replace is not included here: the pinned Verus
// has no Option::replace specification. No assumed contract is added.

}
