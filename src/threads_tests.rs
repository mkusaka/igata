#[test]
fn cancellation_before_notify_wins_and_releases_the_waiter() {
    use std::time::{Duration, Instant};

    let mut rt = Runtime::new(Limits::default(), 1, 1, 0, 0).unwrap();
    rt.share_memories(&[0]).unwrap();
    let memory = rt.shared_memory(0).unwrap();
    let mut agent = rt.clone();
    let deadline = Instant::now() + Duration::from_secs(10);
    agent.limits.deadline = Some(deadline);
    let waiter = std::thread::spawn(move || agent.atomic_wait(0, 4, 0, 0, 0, u64::MAX));
    while memory.waiter_count(0) == 0 {
        assert!(Instant::now() < deadline, "waiter did not register");
        std::thread::yield_now();
    }
    {
        // The waiter cannot observe cancellation until the wake is also visible.
        let mut state = memory.lock();
        rt.limits.cancel.store(true, Ordering::Relaxed);
        assert_eq!(state.notify(0, 1), 1);
    }
    assert_eq!(waiter.join().unwrap(), Err(Trap::Cancelled));
    assert_eq!(memory.waiter_count(0), 0);
    assert_eq!(rt.atomic_notify(0, 0, 1), Ok(0));
}
