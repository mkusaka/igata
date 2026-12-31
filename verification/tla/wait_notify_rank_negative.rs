use vstd::prelude::*;
use crate::defs::*;
use crate::wait_protocol::*;
use crate::wait_notify_rank::*;
verus! {
proof fn incorrect_foreign_address_gives_service()
    ensures useful(example_registered(),example_registered()),
{
    let s=example_registered();
    assert(wait_inv(s) && queued(s));
    if useful(s,s) { service_step(s,s); }
}
proof fn incorrect_zero_low_word_advances_rank()
    ensures after_notify(example_registered(),0x1_0000_0000u64).ahead < example_registered().ahead,
{
    let s=example_registered();
    assert(wait_inv(s));
    lemma_notify_rank(s,0x1_0000_0000u64);
}
proof fn incorrect_poll_fairness_alone_reaches_ready_or_return()
    ensures eventually(done()).satisfied_by(stalled_queue().suffix(1)),
{ stalled_queue_witness(); }
proof fn incorrect_equal_to_ahead_selects_waiter()
    ensures ready(after_notify(example_registered(),2)),
{ assert(wait_inv(example_registered())); lemma_notify_rank(example_registered(),2); }
proof fn incorrect_notified_cancelled_poll_returns_woken()
    ensures poll_result(example_ready(),TickObservation { owner_cancel_seen:true,request_cancel_seen:false,deadline_expired:false },false)
        == Some(WaitResult::Woken),
{}
}
