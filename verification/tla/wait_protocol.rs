//! Proof-only distinguished waiter projection of the Igata lock protocol.
//! One resolved memory/address, arbitrary FIFO depth; other waiters are
//! anonymous, and their arrivals/removals are nondeterministic. The model
//! does not establish native mutex/atomic/Condvar or scheduler refinement.
use vstd::prelude::*;
use crate::defs::*;
use crate::rules::*;

verus! {

pub ghost enum WaitResult {
    Woken,
    Mismatch,
    Timeout,
    Cancelled,
    DeadlineExceeded,
}

pub ghost enum WaitPhase {
    New,
    Queued,
    Ready,
    Returned(WaitResult),
}

pub ghost struct TickObservation {
    pub owner_cancel_seen: bool,
    pub request_cancel_seen: bool,
    pub deadline_expired: bool,
}

// A zero-cost checkpoint cannot exhaust fuel. Its sampled cancel/deadline
// priority precedes both entry comparison and a registered waiter's ready
// and timeout tests. This does not model eventual observation of a signal.
pub open spec fn tick_error(o: TickObservation) -> Option<WaitResult> {
    if o.owner_cancel_seen || o.request_cancel_seen { Some(WaitResult::Cancelled) }
    else if o.deadline_expired { Some(WaitResult::DeadlineExceeded) }
    else { None }
}

pub open spec fn entry_result(o: TickObservation, matches: bool, timeout: u64) -> Option<WaitResult> {
    match tick_error(o) {
        Some(trap) => Some(trap),
        None => if !matches { Some(WaitResult::Mismatch) }
            else if timeout == 0 { Some(WaitResult::Timeout) }
            else { None },
    }
}

pub open spec fn finite_timeout(timeout: u64) -> bool {
    0 < timeout && timeout <= 0x7fff_ffff_ffff_ffffu64
}

pub ghost struct WaitState {
    pub phase: WaitPhase,
    pub queue_len: nat,
    // The tracked waiter's zero-based FIFO rank while Queued; zero otherwise.
    pub ahead: nat,
    pub finite: bool,
    pub registered: bool,
    pub was_notified: bool,
}

pub ghost enum WaitAction {
    Stutter,
    // Access width, effective address, bounds and shared-ness are already
    // validated. Compare and registration are one abstract lock transition.
    Enter(TickObservation, bool, u64),
    OtherJoin,
    OtherExitAhead,
    OtherExitBehind,
    Notify(u64),
    NotifyOtherAddress,
    // Time expiry and cancellation/deadline observations are sampled inputs
    // on lock reacquisition; spurious wake and polling stutter are allowed.
    Poll(TickObservation, bool),
}

pub open spec fn initial_wait(other_waiters: nat) -> WaitState {
    WaitState { phase: WaitPhase::New, queue_len: other_waiters, ahead: 0,
        finite: false, registered: false, was_notified: false }
}

pub open spec fn wait_init(s: WaitState) -> bool { s == initial_wait(s.queue_len) }
pub open spec fn returned(s: WaitState) -> bool { matches!(s.phase, WaitPhase::Returned(_)) }
pub open spec fn ready(s: WaitState) -> bool { s.phase == WaitPhase::Ready }
pub open spec fn queued(s: WaitState) -> bool { s.phase == WaitPhase::Queued }

// Shared::notify uses count as u32, and removes only the selected prefix.
// The ordinary executable host targets have usize >= 32 bits. This pure
// projection uses mathematical natural queue sizes and the i32 count bits.
pub open spec fn notify_count(len: nat, raw_count: u64) -> nat {
    let limit = raw_count as u32 as nat;
    if len < limit { len } else { limit }
}

pub open spec fn fifo_selected(q: Seq<nat>, raw_count: u64) -> Seq<nat> {
    q.subrange(0, notify_count(q.len(), raw_count) as int)
}

pub open spec fn fifo_remaining(q: Seq<nat>, raw_count: u64) -> Seq<nat> {
    q.subrange(notify_count(q.len(), raw_count) as int, q.len() as int)
}

pub proof fn lemma_fifo_prefix(q: Seq<nat>, raw_count: u64, rank: nat)
    requires rank < q.len(),
    ensures
        notify_count(q.len(), raw_count) <= raw_count as u32 as nat,
        notify_count(q.len(), raw_count) <= q.len(),
        fifo_selected(q, raw_count).len() == notify_count(q.len(), raw_count),
        fifo_remaining(q, raw_count).len() + notify_count(q.len(), raw_count) == q.len(),
        fifo_selected(q, raw_count) + fifo_remaining(q, raw_count) == q,
        rank < notify_count(q.len(), raw_count) ==> fifo_selected(q, raw_count)[rank as int] == q[rank as int],
        rank >= notify_count(q.len(), raw_count) ==> fifo_remaining(q, raw_count)[
            (rank - notify_count(q.len(), raw_count)) as int] == q[rank as int],
{
    let prefix = fifo_selected(q, raw_count);
    let suffix = fifo_remaining(q, raw_count);
    assert(prefix + suffix =~= q);
}

pub open spec fn after_notify(s: WaitState, count: u64) -> WaitState {
    let n = notify_count(s.queue_len, count);
    if queued(s) && n > s.ahead {
        WaitState { phase: WaitPhase::Ready, queue_len: (s.queue_len - n) as nat,
            ahead: 0, was_notified: true, ..s }
    } else {
        WaitState { queue_len: (s.queue_len - n) as nat,
            ahead: if queued(s) { (s.ahead - n) as nat } else { 0 }, ..s }
    }
}

// On error/timeout, retain removes this waiter if it is still queued.
// A ready waiter was already drained by notify, so there is no second removal.
pub open spec fn finish_wait(s: WaitState, outcome: WaitResult) -> WaitState {
    WaitState { phase: WaitPhase::Returned(outcome), queue_len: if queued(s) {
        (s.queue_len - 1) as nat } else { s.queue_len }, ahead: 0, ..s }
}

pub open spec fn poll_result(s: WaitState, o: TickObservation, elapsed: bool) -> Option<WaitResult> {
    match tick_error(o) {
        Some(trap) => Some(trap),
        None => if ready(s) { Some(WaitResult::Woken) }
            else if s.finite && elapsed { Some(WaitResult::Timeout) }
            else { None },
    }
}

pub open spec fn wait_step(s: WaitState, a: WaitAction) -> Option<WaitState> {
    match a {
        WaitAction::Stutter | WaitAction::NotifyOtherAddress => Some(s),
        WaitAction::Enter(o, matches, timeout) => if s.phase != WaitPhase::New { None }
            else { match entry_result(o, matches, timeout) {
                Some(outcome) => Some(finish_wait(s, outcome)),
                None => Some(WaitState { phase: WaitPhase::Queued, queue_len: s.queue_len + 1,
                    ahead: s.queue_len, finite: finite_timeout(timeout), registered: true, ..s }),
            } },
        WaitAction::OtherJoin => Some(WaitState { queue_len: s.queue_len + 1, ..s }),
        WaitAction::OtherExitAhead => if queued(s) && s.ahead > 0 {
            Some(WaitState { queue_len: (s.queue_len - 1) as nat, ahead: (s.ahead - 1) as nat, ..s })
        } else { None },
        WaitAction::OtherExitBehind => if (queued(s) && s.queue_len > s.ahead + 1)
            || (!queued(s) && s.queue_len > 0) {
            Some(WaitState { queue_len: (s.queue_len - 1) as nat, ..s })
        } else { None },
        WaitAction::Notify(count) => Some(after_notify(s, count)),
        WaitAction::Poll(o, elapsed) => if !queued(s) && !ready(s) { None }
            else { match poll_result(s, o, elapsed) {
                Some(outcome) => Some(finish_wait(s, outcome)),
                None => Some(s),
            } },
    }
}

pub open spec fn wait_inv(s: WaitState) -> bool {
    (queued(s) ==> s.ahead < s.queue_len && s.registered && !s.was_notified)
    && (!queued(s) ==> s.ahead == 0)
    && (ready(s) ==> s.registered && s.was_notified)
    && (s.phase == WaitPhase::New ==> !s.registered && !s.was_notified && !s.finite)
    && (s.was_notified ==> s.registered && (ready(s)
        || s.phase == WaitPhase::Returned(WaitResult::Woken)
        || s.phase == WaitPhase::Returned(WaitResult::Cancelled)
        || s.phase == WaitPhase::Returned(WaitResult::DeadlineExceeded)))
    && (s.phase == WaitPhase::Returned(WaitResult::Woken) ==> s.was_notified)
    && (s.phase == WaitPhase::Returned(WaitResult::Mismatch) ==> !s.registered)
    && (s.phase == WaitPhase::Returned(WaitResult::Timeout) && s.registered ==> s.finite)
}

pub open spec fn wait_step_safe(s: WaitState, t: WaitState) -> bool {
    (s.registered ==> t.registered && t.finite == s.finite)
    && (s.was_notified ==> t.was_notified)
    && (returned(s) ==> t.phase == s.phase)
    && (queued(s) && !queued(t) ==> t.was_notified || returned(t))
    && (ready(s) ==> ready(t) || returned(t))
}

pub proof fn lemma_entry_priority(o: TickObservation, matches: bool, timeout: u64)
    ensures
        o.owner_cancel_seen || o.request_cancel_seen ==> entry_result(o, matches, timeout) == Some(WaitResult::Cancelled),
        !o.owner_cancel_seen && !o.request_cancel_seen && o.deadline_expired
            ==> entry_result(o, matches, timeout) == Some(WaitResult::DeadlineExceeded),
        tick_error(o) == None && !matches ==> entry_result(o, matches, timeout) == Some(WaitResult::Mismatch),
        tick_error(o) == None && matches && timeout == 0 ==> entry_result(o, matches, timeout) == Some(WaitResult::Timeout),
        tick_error(o) == None && matches && timeout > 0 ==> entry_result(o, matches, timeout) == None,
        timeout > 0 ==> (finite_timeout(timeout) <==> (timeout as i64) >= 0),
{
    assert((timeout as i64) >= 0 <==> timeout <= 0x7fff_ffff_ffff_ffffu64) by(bit_vector);
}

pub proof fn lemma_register_at_tail(s: WaitState, o: TickObservation, timeout: u64)
    requires wait_inv(s), s.phase == WaitPhase::New, tick_error(o) == None, timeout > 0,
    ensures wait_step(s, WaitAction::Enter(o, true, timeout)) == Some(WaitState {
        phase: WaitPhase::Queued, queue_len: s.queue_len + 1, ahead: s.queue_len,
        finite: finite_timeout(timeout), registered: true, ..s }),
{
}

pub proof fn lemma_notify_rank(s: WaitState, count: u64)
    requires wait_inv(s),
    ensures
        after_notify(s, count).queue_len + notify_count(s.queue_len, count) == s.queue_len,
        queued(s) && s.ahead < notify_count(s.queue_len, count) ==> ready(after_notify(s, count))
            && after_notify(s, count).was_notified && after_notify(s, count).ahead == 0,
        queued(s) && s.ahead >= notify_count(s.queue_len, count) ==> queued(after_notify(s, count))
            && after_notify(s, count).ahead + notify_count(s.queue_len, count) == s.ahead,
        !queued(s) ==> after_notify(s, count).phase == s.phase,
        wait_step(s, WaitAction::NotifyOtherAddress) == Some(s),
{
}

// Relate the distinguished rank transition to the exact abstract FIFO
// drain of an arbitrary concrete sequence of waiter identity tokens.
pub proof fn lemma_notify_fifo_projection(s: WaitState, q: Seq<nat>, count: u64)
    requires wait_inv(s), queued(s), q.len() == s.queue_len,
    ensures
        after_notify(s, count).queue_len == fifo_remaining(q, count).len(),
        ready(after_notify(s, count)) <==> s.ahead < fifo_selected(q, count).len(),
        ready(after_notify(s, count)) ==> fifo_selected(q, count)[s.ahead as int] == q[s.ahead as int],
        queued(after_notify(s, count)) ==> fifo_remaining(q, count)[after_notify(s, count).ahead as int] == q[s.ahead as int],
{
    lemma_fifo_prefix(q, count, s.ahead);
    lemma_notify_rank(s, count);
}

pub proof fn lemma_notify_count_low32(s: WaitState)
    requires wait_inv(s),
    ensures notify_count(s.queue_len, 0x1_0000_0000u64) == 0,
        after_notify(s, 0x1_0000_0000u64) == s,
        notify_count(s.queue_len, 0x1_0000_0001u64) == notify_count(s.queue_len, 1),
{
    assert(0x1_0000_0000u64 as u32 == 0 && 0x1_0000_0001u64 as u32 == 1) by(bit_vector);
}

pub proof fn lemma_immediate_return_does_not_register(s: WaitState, o: TickObservation, matches: bool, timeout: u64, r: WaitResult)
    requires wait_inv(s), s.phase == WaitPhase::New, entry_result(o, matches, timeout) == Some(r),
    ensures wait_step(s, WaitAction::Enter(o, matches, timeout)) == Some(WaitState {
        phase: WaitPhase::Returned(r), ..s }),
{
}

pub proof fn lemma_poll_priority_and_cleanup(s: WaitState, o: TickObservation, elapsed: bool)
    requires wait_inv(s), queued(s) || ready(s),
    ensures
        (o.owner_cancel_seen || o.request_cancel_seen) ==> poll_result(s, o, elapsed) == Some(WaitResult::Cancelled),
        !o.owner_cancel_seen && !o.request_cancel_seen && o.deadline_expired
            ==> poll_result(s, o, elapsed) == Some(WaitResult::DeadlineExceeded),
        tick_error(o) == None && ready(s) ==> poll_result(s, o, elapsed) == Some(WaitResult::Woken),
        tick_error(o) == None && queued(s) && s.finite && elapsed
            ==> poll_result(s, o, elapsed) == Some(WaitResult::Timeout),
        tick_error(o) == None && queued(s) && (!s.finite || !elapsed)
            ==> wait_step(s, WaitAction::Poll(o, elapsed)) == Some(s),
        match poll_result(s, o, elapsed) {
            Some(outcome) => {
                let finished = finish_wait(s, outcome);
                wait_step(s, WaitAction::Poll(o, elapsed)) == Some(finished)
                    && returned(finished) && finished.ahead == 0
                    && finished.queue_len + (if queued(s) { 1nat } else { 0nat }) == s.queue_len
            },
            None => true,
        },
{
}

pub proof fn lemma_wait_step(s: WaitState, a: WaitAction)
    requires wait_inv(s),
    ensures match wait_step(s, a) {
        Some(t) => wait_inv(t) && wait_step_safe(s, t),
        None => true,
    },
{
    match a {
        WaitAction::Enter(o, matches, timeout) => { lemma_entry_priority(o, matches, timeout); },
        WaitAction::Notify(count) => { lemma_notify_rank(s, count); },
        WaitAction::Poll(o, elapsed) => {
            if queued(s) || ready(s) { lemma_poll_priority_and_cleanup(s, o, elapsed); }
        },
        _ => {},
    }
}

pub open spec fn wait_next(s: WaitState, t: WaitState) -> bool {
    exists |a: WaitAction| #[trigger] wait_step(s, a) == Some(t)
}

pub proof fn lemma_wait_next(s: WaitState, t: WaitState)
    requires wait_inv(s), wait_next(s, t),
    ensures wait_inv(t), wait_step_safe(s, t),
{
    let a = choose |a: WaitAction| wait_step(s, a) == Some(t);
    lemma_wait_step(s, a);
}

pub open spec fn wait_spec() -> TempPred<WaitState> {
    lift_state(|s: WaitState| wait_init(s))
        .and(always(lift_action(|s: WaitState, t: WaitState| wait_next(s, t))))
}

pub proof fn wait_temporal_safety()
    ensures wait_spec().entails(always(lift_state(|s: WaitState| wait_inv(s)))),
        wait_spec().entails(always(lift_action(|s: WaitState, t: WaitState| wait_step_safe(s, t)))),
{
    let init = |s: WaitState| wait_init(s);
    let next = |s: WaitState, t: WaitState| wait_next(s, t);
    let inv = |s: WaitState| wait_inv(s);
    let spec = wait_spec();
    assert forall |s: WaitState| #[trigger] init(s) implies inv(s) by {}
    assert forall |s: WaitState, t: WaitState| inv(s) && #[trigger] next(s, t)
        implies inv(t) by { lemma_wait_next(s, t); }
    assert(spec.entails(lift_state(init)));
    assert(spec.entails(always(lift_action(next))));
    init_invariant(spec, init, next, inv);
    assert(spec.entails(always(lift_state(inv))));
    let safe = lift_action(|s: WaitState, t: WaitState| wait_step_safe(s, t));
    assert forall |ex: Execution<WaitState>| spec.satisfied_by(ex)
        implies #[trigger] always(safe).satisfied_by(ex) by {
        assert(spec.implies(always(lift_state(inv))).satisfied_by(ex));
        assert(always(lift_state(inv)).satisfied_by(ex));
        assert(spec.implies(always(lift_action(next))).satisfied_by(ex));
        assert(always(lift_action(next)).satisfied_by(ex));
        assert forall |i: nat| #[trigger] safe.satisfied_by(ex.suffix(i)) by {
            let e = ex.suffix(i);
            assert(lift_state(inv).satisfied_by(e));
            assert(lift_action(next).satisfied_by(e));
            assert(inv(e.head()));
            assert(next(e.head(), e.head_next()));
            lemma_wait_next(e.head(), e.head_next());
        }
    }
}

pub open spec fn poll_action(s: WaitState, t: WaitState) -> bool {
    exists |o: TickObservation, elapsed: bool| #[trigger] wait_step(s, WaitAction::Poll(o, elapsed)) == Some(t)
}

pub proof fn lemma_ready_progress(s: WaitState, t: WaitState)
    requires ready(s), wait_next(s, t),
    ensures ready(t) || returned(t),
{
    let a = choose |a: WaitAction| wait_step(s, a) == Some(t);
}

pub proof fn lemma_ready_poll_finishes(s: WaitState, t: WaitState)
    requires ready(s), poll_action(s, t),
    ensures returned(t),
{
    let (o, elapsed) = choose |o: TickObservation, elapsed: bool|
        wait_step(s, WaitAction::Poll(o, elapsed)) == Some(t);
}

pub open spec fn fair_wait_spec() -> TempPred<WaitState> {
    wait_spec().and(generalized_weak_fairness(
        |s: WaitState| ready(s), |s: WaitState, t: WaitState| poll_action(s, t)))
}

// Explicit weak fairness for reacquiring/polling a continuously ready
// waiter is sufficient for completion, but not specifically Woken (the
// sampled tick can trap first). No fairness/clock/notification guarantee
// is asserted for an unnotified waiter or real-time timeout.
pub proof fn ready_wait_liveness()
    ensures fair_wait_spec().entails(lift_state(|s: WaitState| ready(s))
        .leads_to(lift_state(|s: WaitState| returned(s)))),
{
    let spec = fair_wait_spec();
    let next = lift_action(|s: WaitState, t: WaitState| wait_next(s, t));
    let forward = lift_action(|s: WaitState, t: WaitState| poll_action(s, t));
    let p = lift_state(|s: WaitState| ready(s));
    let q = lift_state(|s: WaitState| returned(s));
    let keep = p.and(next).implies(later(p).or(later(q)));
    let progress = p.and(next).and(forward).implies(later(q));
    assert(spec.entails(always(next)));
    assert(spec.entails(always(p).leads_to(forward)));
    assert forall |ex: Execution<WaitState>| spec.satisfied_by(ex)
        implies #[trigger] always(keep).satisfied_by(ex) by {
        assert forall |i: nat| #[trigger] keep.satisfied_by(ex.suffix(i)) by {
            let e = ex.suffix(i);
            if p.satisfied_by(e) && next.satisfied_by(e) {
                lemma_ready_progress(e.head(), e.head_next());
                assert(e.suffix(1).head() == e.head_next());
            }
        }
    }
    assert forall |ex: Execution<WaitState>| spec.satisfied_by(ex)
        implies #[trigger] always(progress).satisfied_by(ex) by {
        assert forall |i: nat| #[trigger] progress.satisfied_by(ex.suffix(i)) by {
            let e = ex.suffix(i);
            if p.and(next).and(forward).satisfied_by(e) {
                lemma_ready_poll_finishes(e.head(), e.head_next());
                assert(e.suffix(1).head() == e.head_next());
            }
        }
    }
    wf1_variant(spec, next, forward, p, q);
}

pub open spec fn clear_tick() -> TickObservation {
    TickObservation { owner_cancel_seen: false, request_cancel_seen: false, deadline_expired: false }
}

pub open spec fn example_registered() -> WaitState {
    wait_step(initial_wait(2), WaitAction::Enter(clear_tick(), true, u64::MAX)).unwrap()
}

pub open spec fn example_ready() -> WaitState {
    wait_step(example_registered(), WaitAction::Notify(3)).unwrap()
}

pub open spec fn example_returned() -> WaitState {
    wait_step(example_ready(), WaitAction::Poll(clear_tick(), false)).unwrap()
}

pub open spec fn stalled_wait_execution() -> Execution<WaitState> {
    Execution { nat_to_state: |i: nat| if i == 0 { initial_wait(2) }
        else if i == 1 { example_registered() } else { example_ready() } }
}

pub open spec fn fair_wait_execution() -> Execution<WaitState> {
    Execution { nat_to_state: |i: nat| if i == 0 { initial_wait(2) }
        else if i == 1 { example_registered() } else if i == 2 { example_ready() }
        else { example_returned() } }
}

pub proof fn lemma_stalled_wait_execution()
    ensures wait_spec().satisfied_by(stalled_wait_execution()),
        ready(stalled_wait_execution().suffix(2).head()),
        !eventually(lift_state(|s: WaitState| returned(s))).satisfied_by(stalled_wait_execution().suffix(2)),
{
    let ex = stalled_wait_execution();
    let next = lift_action(|s: WaitState, t: WaitState| wait_next(s, t));
    assert(wait_init(ex.head()));
    assert forall |i: nat| #[trigger] next.satisfied_by(ex.suffix(i)) by {
        let e = ex.suffix(i);
        if i == 0 {
            assert(wait_step(e.head(), WaitAction::Enter(clear_tick(), true, u64::MAX)) == Some(e.head_next()));
        } else if i == 1 {
            assert(wait_step(e.head(), WaitAction::Notify(3)) == Some(e.head_next()));
        } else {
            assert(wait_step(e.head(), WaitAction::Stutter) == Some(e.head_next()));
        }
    }
    let q = lift_state(|s: WaitState| returned(s));
    assert forall |i: nat| !q.satisfied_by(#[trigger] ex.suffix(2).suffix(i)) by {}
}

pub proof fn lemma_fair_wait_execution()
    ensures fair_wait_spec().satisfied_by(fair_wait_execution()),
        ready(fair_wait_execution().suffix(2).head()),
        fair_wait_execution().suffix(3).head().phase == WaitPhase::Returned(WaitResult::Woken),
{
    let ex = fair_wait_execution();
    let next = lift_action(|s: WaitState, t: WaitState| wait_next(s, t));
    assert(wait_init(ex.head()));
    assert forall |i: nat| #[trigger] next.satisfied_by(ex.suffix(i)) by {
        let e = ex.suffix(i);
        if i == 0 {
            assert(wait_step(e.head(), WaitAction::Enter(clear_tick(), true, u64::MAX)) == Some(e.head_next()));
        } else if i == 1 {
            assert(wait_step(e.head(), WaitAction::Notify(3)) == Some(e.head_next()));
        } else if i == 2 {
            assert(wait_step(e.head(), WaitAction::Poll(clear_tick(), false)) == Some(e.head_next()));
        } else {
            assert(wait_step(e.head(), WaitAction::Stutter) == Some(e.head_next()));
        }
    }
    let p = lift_state(|s: WaitState| ready(s));
    let f = lift_action(|s: WaitState, t: WaitState| poll_action(s, t));
    let eventual = always(p).implies(eventually(f));
    assert forall |i: nat| #[trigger] eventual.satisfied_by(ex.suffix(i)) by {
        let e = ex.suffix(i);
        assert(!p.satisfied_by(e.suffix(3)));
        assert(!always(p).satisfied_by(e));
    }
}

}
