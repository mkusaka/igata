//! Proof-only one-request worker protocol over the official Verus-TLA
//! execution/temporal definitions. This is not native Runtime refinement.
use vstd::prelude::*;
use crate::defs::*;
use crate::rules::*;

verus! {

pub ghost enum Phase {
    Queued,
    InitialTick,
    Guest,
    FinalTick,
    Settled,
    Published,
    Consumed,
}

pub ghost enum Outcome {
    Pending,
    Success,
    Cancelled,
    DeadlineExceeded,
    FuelExhausted,
    GuestTrap,
}

pub ghost enum TickResult {
    Ok,
    Cancelled,
    DeadlineExceeded,
    FuelExhausted,
}

pub ghost struct Observations {
    pub owner_cancel_seen: bool,
    pub request_cancel_seen: bool,
    pub deadline_expired: bool,
}

pub ghost struct TickRecord {
    pub before: nat,
    pub cost: nat,
    pub observations: Observations,
    pub result: TickResult,
    pub after: nat,
}

pub ghost struct WorkerState {
    pub phase: Phase,
    pub initial_fuel: nat,
    pub fuel: nat,
    pub debited: nat,
    pub request_cancelled: bool,
    pub outcome: Outcome,
    pub last_tick: Option<TickRecord>,
    pub consumer_live: bool,
    pub waker_registered: bool,
    pub publications: nat,
    pub consumptions: nat,
    pub notify_pending: bool,
    pub notified: bool,
    pub wake_pending: bool,
    pub woke: bool,
}

pub ghost enum WorkerAction {
    Stutter,
    Start,
    RequestCancel,
    DropFuture,
    PollPending,
    Checkpoint(nat, Observations),
    GuestReturns,
    GuestFails,
    AbortRequest,
    Publish,
    Notify,
    Wake,
    Consume,
}

pub open spec fn initial_state(fuel: nat) -> WorkerState {
    WorkerState {
        phase: Phase::Queued,
        initial_fuel: fuel, fuel, debited: 0,
        request_cancelled: false, outcome: Outcome::Pending, last_tick: None,
        consumer_live: true, waker_registered: false,
        publications: 0, consumptions: 0,
        notify_pending: false, notified: false, wake_pending: false, woke: false,
    }
}

pub open spec fn worker_init(s: WorkerState) -> bool {
    s.initial_fuel <= 18446744073709551615 && s == initial_state(s.initial_fuel)
}

// Runtime::tick: sampled owner/request cancellation, sampled deadline,
// checked fuel subtraction. No eventual relaxed-load visibility or clock
// fairness is assumed. A failed fuel debit preserves the previous fuel.
pub open spec fn tick_result(fuel: nat, cost: nat, o: Observations) -> TickResult {
    if o.owner_cancel_seen || o.request_cancel_seen { TickResult::Cancelled }
    else if o.deadline_expired { TickResult::DeadlineExceeded }
    else if fuel < cost { TickResult::FuelExhausted }
    else { TickResult::Ok }
}

pub open spec fn tick_after(fuel: nat, cost: nat, o: Observations) -> nat {
    if tick_result(fuel, cost, o) == TickResult::Ok { (fuel - cost) as nat } else { fuel }
}

pub open spec fn trap_outcome(result: TickResult) -> Outcome {
    match result {
        TickResult::Ok => Outcome::Success,
        TickResult::Cancelled => Outcome::Cancelled,
        TickResult::DeadlineExceeded => Outcome::DeadlineExceeded,
        TickResult::FuelExhausted => Outcome::FuelExhausted,
    }
}

pub open spec fn pending_phase(phase: Phase) -> bool {
    phase == Phase::Queued || phase == Phase::InitialTick || phase == Phase::Guest
        || phase == Phase::FinalTick || phase == Phase::Settled
}

pub open spec fn active_phase(phase: Phase) -> bool {
    phase == Phase::InitialTick || phase == Phase::Guest || phase == Phase::FinalTick
}

pub open spec fn checkpoint(s: WorkerState, cost: nat, o: Observations) -> Option<WorkerState> {
    if !active_phase(s.phase) || cost > 18446744073709551615
        || (s.phase != Phase::Guest && cost != 0)
        || (o.request_cancel_seen && !s.request_cancelled)
    {
        None
    } else {
        let result = tick_result(s.fuel, cost, o);
        let after = tick_after(s.fuel, cost, o);
        let record = TickRecord { before: s.fuel, cost, observations: o, result, after };
        if result != TickResult::Ok {
            Some(WorkerState { phase: Phase::Settled, outcome: trap_outcome(result),
                last_tick: Some(record), ..s })
        } else {
            let phase = match s.phase {
                Phase::InitialTick => Phase::Guest,
                Phase::FinalTick => Phase::Settled,
                _ => s.phase,
            };
            Some(WorkerState { phase, fuel: after, debited: s.debited + cost,
                last_tick: Some(record),
                outcome: if s.phase == Phase::FinalTick { Outcome::Success } else { s.outcome }, ..s })
        }
    }
}

// Complete publishes result and takes the current waker under its lock.
// The notification and external wake occur after releasing that lock;
// a consumer may take the published result before either happens.
pub open spec fn worker_step(s: WorkerState, a: WorkerAction) -> Option<WorkerState> {
    match a {
        WorkerAction::Stutter => Some(s),
        WorkerAction::Start => if s.phase == Phase::Queued {
            Some(WorkerState { phase: Phase::InitialTick, ..s })
        } else { None },
        WorkerAction::RequestCancel => Some(WorkerState { request_cancelled: true, ..s }),
        WorkerAction::DropFuture => Some(WorkerState { consumer_live: false,
            request_cancelled: true, waker_registered: false, ..s }),
        WorkerAction::PollPending => if s.consumer_live && pending_phase(s.phase) {
            Some(WorkerState { waker_registered: true, ..s })
        } else { None },
        WorkerAction::Checkpoint(cost, o) => checkpoint(s, cost, o),
        WorkerAction::GuestReturns => if s.phase == Phase::Guest {
            Some(WorkerState { phase: Phase::FinalTick, ..s })
        } else { None },
        WorkerAction::GuestFails => if s.phase == Phase::Guest {
            Some(WorkerState { phase: Phase::Settled, outcome: Outcome::GuestTrap, ..s })
        } else { None },
        // Receiver abandonment/shutdown/unwinding can drop an unanswered
        // Request. It will publish a cancelled response, not a success.
        WorkerAction::AbortRequest => if s.phase == Phase::Queued || active_phase(s.phase) {
            Some(WorkerState { phase: Phase::Settled, outcome: Outcome::Cancelled, ..s })
        } else { None },
        WorkerAction::Publish => if s.phase == Phase::Settled {
            Some(WorkerState { phase: Phase::Published, publications: s.publications + 1,
                waker_registered: false, notify_pending: true, wake_pending: s.waker_registered, ..s })
        } else { None },
        WorkerAction::Notify => if s.notify_pending {
            Some(WorkerState { notify_pending: false, notified: true, ..s })
        } else { None },
        WorkerAction::Wake => if s.wake_pending && s.notified {
            Some(WorkerState { wake_pending: false, woke: true, ..s })
        } else { None },
        WorkerAction::Consume => if s.consumer_live && s.phase == Phase::Published {
            Some(WorkerState { phase: Phase::Consumed, consumptions: s.consumptions + 1,
                consumer_live: false, ..s })
        } else { None },
    }
}

pub open spec fn worker_next(s: WorkerState, t: WorkerState) -> bool {
    exists |a: WorkerAction| #[trigger] worker_step(s, a) == Some(t)
}

pub open spec fn worker_invariant(s: WorkerState) -> bool {
    s.initial_fuel <= 18446744073709551615
    && s.fuel + s.debited == s.initial_fuel
    && s.publications <= 1 && s.consumptions <= s.publications
    && (s.publications == 1 <==> s.phase == Phase::Published || s.phase == Phase::Consumed)
    && (s.consumptions == 1 <==> s.phase == Phase::Consumed)
    && (s.outcome != Outcome::Pending <==> s.phase == Phase::Settled
        || s.phase == Phase::Published || s.phase == Phase::Consumed)
    && (s.waker_registered ==> s.consumer_live && s.publications == 0)
    && (s.phase == Phase::Consumed ==> !s.consumer_live)
    && ((s.notify_pending || s.notified) <==> s.publications == 1)
    && !(s.notify_pending && s.notified)
    && ((s.wake_pending || s.woke) ==> s.publications == 1)
    && !(s.wake_pending && s.woke)
    && (s.woke ==> s.notified)
    && match s.last_tick {
        Some(record) =>
            record.cost <= 18446744073709551615
            && record.result == tick_result(record.before, record.cost, record.observations)
            && record.after == tick_after(record.before, record.cost, record.observations)
            && record.after == s.fuel,
        None => s.debited == 0,
    }
}

pub open spec fn worker_step_safety(s: WorkerState, t: WorkerState) -> bool {
    t.initial_fuel == s.initial_fuel && t.fuel <= s.fuel && t.debited >= s.debited
    && t.publications >= s.publications && t.consumptions >= s.consumptions
    && (s.request_cancelled ==> t.request_cancelled)
    && (s.notified ==> t.notified) && (s.woke ==> t.woke)
    && (s.outcome != Outcome::Pending ==> t.outcome == s.outcome)
}

pub proof fn lemma_tick_priority(fuel: nat, cost: nat, o: Observations)
    ensures
        o.owner_cancel_seen || o.request_cancel_seen ==> tick_result(fuel, cost, o) == TickResult::Cancelled,
        !o.owner_cancel_seen && !o.request_cancel_seen && o.deadline_expired
            ==> tick_result(fuel, cost, o) == TickResult::DeadlineExceeded,
        !o.owner_cancel_seen && !o.request_cancel_seen && !o.deadline_expired && fuel < cost
            ==> tick_result(fuel, cost, o) == TickResult::FuelExhausted,
        tick_result(fuel, cost, o) != TickResult::Ok ==> tick_after(fuel, cost, o) == fuel,
        tick_result(fuel, cost, o) == TickResult::Ok ==> tick_after(fuel, cost, o) + cost == fuel,
{
}

pub proof fn lemma_worker_step(s: WorkerState, a: WorkerAction)
    requires worker_invariant(s),
    ensures match worker_step(s, a) {
        Some(t) => worker_invariant(t) && worker_step_safety(s, t),
        None => true,
    },
{
    if let WorkerAction::Checkpoint(cost, o) = a {
        lemma_tick_priority(s.fuel, cost, o);
    }
}

pub proof fn lemma_worker_next(s: WorkerState, t: WorkerState)
    requires worker_invariant(s), worker_next(s, t),
    ensures worker_invariant(t), worker_step_safety(s, t),
{
    let a = choose |a: WorkerAction| worker_step(s, a) == Some(t);
    lemma_worker_step(s, a);
}

pub open spec fn worker_spec() -> TempPred<WorkerState> {
    lift_state(|s: WorkerState| worker_init(s))
        .and(always(lift_action(|s: WorkerState, t: WorkerState| worker_next(s, t))))
}

pub proof fn worker_temporal_safety()
    ensures worker_spec().entails(always(lift_state(|s: WorkerState| worker_invariant(s)))),
        worker_spec().entails(always(lift_action(|s: WorkerState, t: WorkerState| worker_step_safety(s, t)))),
{
    let init = |s: WorkerState| worker_init(s);
    let next = |s: WorkerState, t: WorkerState| worker_next(s, t);
    let inv = |s: WorkerState| worker_invariant(s);
    let spec = worker_spec();
    assert forall |s: WorkerState| #[trigger] init(s) implies inv(s) by {}
    assert forall |s: WorkerState, t: WorkerState| inv(s) && #[trigger] next(s, t)
        implies inv(t) by { lemma_worker_next(s, t); }
    assert(spec.entails(lift_state(init)));
    assert(spec.entails(always(lift_action(next))));
    init_invariant(spec, init, next, inv);
    assert(spec.entails(always(lift_state(inv))));

    let safe = lift_action(|s: WorkerState, t: WorkerState| worker_step_safety(s, t));
    assert forall |ex: Execution<WorkerState>| spec.satisfied_by(ex)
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
            lemma_worker_next(e.head(), e.head_next());
        }
    }
}

pub open spec fn notify_action(s: WorkerState, t: WorkerState) -> bool {
    worker_step(s, WorkerAction::Notify) == Some(t)
}

pub proof fn lemma_notify_progress(s: WorkerState, t: WorkerState)
    requires s.notify_pending, worker_next(s, t),
    ensures t.notify_pending || t.notified,
{
    let a = choose |a: WorkerAction| worker_step(s, a) == Some(t);
}

pub open spec fn fair_worker_spec() -> TempPred<WorkerState> {
    worker_spec().and(generalized_weak_fairness(
        |s: WorkerState| s.notify_pending,
        |s: WorkerState, t: WorkerState| notify_action(s, t),
    ))
}

// The environment must schedule the continuously pending notify action.
// No assertion is made that the guest or a host callback will finish.
pub proof fn worker_notification_liveness()
    ensures fair_worker_spec().entails(
        lift_state(|s: WorkerState| s.notify_pending)
            .leads_to(lift_state(|s: WorkerState| s.notified))),
{
    let spec = fair_worker_spec();
    let next = lift_action(|s: WorkerState, t: WorkerState| worker_next(s, t));
    let forward = lift_action(|s: WorkerState, t: WorkerState| notify_action(s, t));
    let p = lift_state(|s: WorkerState| s.notify_pending);
    let q = lift_state(|s: WorkerState| s.notified);
    let keep = p.and(next).implies(later(p).or(later(q)));
    let progress = p.and(next).and(forward).implies(later(q));
    assert(spec.entails(always(next)));
    assert(spec.entails(always(p).leads_to(forward)));
    assert forall |ex: Execution<WorkerState>| spec.satisfied_by(ex)
        implies #[trigger] always(keep).satisfied_by(ex) by {
        assert forall |i: nat| #[trigger] keep.satisfied_by(ex.suffix(i)) by {
            let e = ex.suffix(i);
            if p.satisfied_by(e) && next.satisfied_by(e) {
                lemma_notify_progress(e.head(), e.head_next());
                assert(e.suffix(1).head() == e.head_next());
            }
        }
    }
    assert forall |ex: Execution<WorkerState>| spec.satisfied_by(ex)
        implies #[trigger] always(progress).satisfied_by(ex) by {
        assert forall |i: nat| #[trigger] progress.satisfied_by(ex.suffix(i)) by {
            let e = ex.suffix(i);
            if p.and(next).and(forward).satisfied_by(e) {
                assert(notify_action(e.head(), e.head_next()));
                assert(e.suffix(1).head() == e.head_next());
            }
        }
    }
    wf1_variant(spec, next, forward, p, q);
}

// Concrete executions witness satisfiability and the need for fairness.
pub open spec fn aborted_state() -> WorkerState {
    worker_step(initial_state(10), WorkerAction::AbortRequest).unwrap()
}

pub open spec fn published_state() -> WorkerState {
    worker_step(aborted_state(), WorkerAction::Publish).unwrap()
}

pub open spec fn notified_state() -> WorkerState {
    worker_step(published_state(), WorkerAction::Notify).unwrap()
}

pub open spec fn stalled_execution() -> Execution<WorkerState> {
    Execution { nat_to_state: |i: nat| if i == 0 { initial_state(10) }
        else if i == 1 { aborted_state() } else { published_state() } }
}

pub open spec fn notified_execution() -> Execution<WorkerState> {
    Execution { nat_to_state: |i: nat| if i == 0 { initial_state(10) }
        else if i == 1 { aborted_state() } else if i == 2 { published_state() }
        else { notified_state() } }
}

pub proof fn lemma_stalled_execution()
    ensures worker_spec().satisfied_by(stalled_execution()),
        stalled_execution().suffix(2).head().notify_pending,
        !eventually(lift_state(|s: WorkerState| s.notified)).satisfied_by(stalled_execution().suffix(2)),
{
    let ex = stalled_execution();
    let next = lift_action(|s: WorkerState, t: WorkerState| worker_next(s, t));
    assert(worker_init(ex.head()));
    assert forall |i: nat| #[trigger] next.satisfied_by(ex.suffix(i)) by {
        let e = ex.suffix(i);
        if i == 0 {
            assert(worker_step(e.head(), WorkerAction::AbortRequest) == Some(e.head_next()));
        } else if i == 1 {
            assert(worker_step(e.head(), WorkerAction::Publish) == Some(e.head_next()));
        } else {
            assert(worker_step(e.head(), WorkerAction::Stutter) == Some(e.head_next()));
        }
    }
    let q = lift_state(|s: WorkerState| s.notified);
    assert forall |i: nat| !q.satisfied_by(#[trigger] ex.suffix(2).suffix(i)) by {}
}

pub proof fn lemma_notified_execution()
    ensures fair_worker_spec().satisfied_by(notified_execution()),
        notified_execution().suffix(2).head().notify_pending,
        notified_execution().suffix(3).head().notified,
{
    let ex = notified_execution();
    let next = lift_action(|s: WorkerState, t: WorkerState| worker_next(s, t));
    assert(worker_init(ex.head()));
    assert forall |i: nat| #[trigger] next.satisfied_by(ex.suffix(i)) by {
        let e = ex.suffix(i);
        if i == 0 {
            assert(worker_step(e.head(), WorkerAction::AbortRequest) == Some(e.head_next()));
        } else if i == 1 {
            assert(worker_step(e.head(), WorkerAction::Publish) == Some(e.head_next()));
        } else if i == 2 {
            assert(worker_step(e.head(), WorkerAction::Notify) == Some(e.head_next()));
        } else {
            assert(worker_step(e.head(), WorkerAction::Stutter) == Some(e.head_next()));
        }
    }
    let p = lift_state(|s: WorkerState| s.notify_pending);
    let f = lift_action(|s: WorkerState, t: WorkerState| notify_action(s, t));
    let eventual = always(p).implies(eventually(f));
    assert forall |i: nat| #[trigger] eventual.satisfied_by(ex.suffix(i)) by {
        let e = ex.suffix(i);
        assert(!p.satisfied_by(e.suffix(3)));
        assert(!always(p).satisfied_by(e));
    }
}

}
