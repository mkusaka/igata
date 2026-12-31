//! Loom schedule exploration of an extracted production notification.
//! The waiter is registered before exploration; cancellation, deadlines,
//! OS scheduling and actual host memory are outside this model.
#![forbid(unsafe_code)]

#[cfg(test)]
mod model {
    use loom::{
        sync::{Arc, Condvar, Mutex, atomic::{AtomicBool, Ordering}},
        thread,
    };
    use std::collections::{BTreeMap, VecDeque};

    struct Waiter {
        ready: AtomicBool,
        wake: Condvar,
    }
    impl Waiter {
        fn new() -> Self {
            Self { ready: AtomicBool::new(false), wake: Condvar::new() }
        }
    }

    #[derive(Default)]
    struct Shared {
        waiting: BTreeMap<usize, VecDeque<Arc<Waiter>>>,
    }

    // build.rs copies the exact Shared::notify function body from
    // src/threads.rs; only the synchronization types and surrounding
    // state are modeled. The negative version changes one expression.
    include!(concat!(env!("OUT_DIR"), "/actual_notify.rs"));

    fn explore(f: impl Fn() + Send + Sync + 'static) {
        let mut model = loom::model::Builder::new();
        // Main plus notifier and waiter. Do not silently truncate the
        // permutation search using environment-provided limits.
        model.max_threads = 3;
        model.max_branches = 1000;
        model.max_permutations = None;
        model.preemption_bound = None;
        model.max_duration = None;
        model.checkpoint_file = None;
        model.expect_explicit_explore = false;
        model.check(f);
    }

    #[test]
    fn registered_waiter_not_lost_between_check_and_wait() {
        explore(|| {
            let waiter = Arc::new(Waiter::new());
            let mut initial = Shared::default();
            initial.waiting.entry(4).or_default().push_back(waiter.clone());
            let shared = Arc::new(Mutex::new(initial));
            let waiter_thread = waiter.clone();
            let wait_shared = shared.clone();
            let wait = thread::spawn(move || {
                let mut state = wait_shared.lock().unwrap();
                // The modeled waiter uses the same lock as notify. No
                // timer or cancellation exists in this particular model.
                while !waiter_thread.ready.load(Ordering::Relaxed) {
                    state = waiter_thread.wake.wait(state).unwrap();
                }
                assert!(waiter_thread.ready.load(Ordering::Relaxed));
            });
            let notify_shared = shared.clone();
            let notify = thread::spawn(move || {
                let mut state = notify_shared.lock().unwrap();
                assert_eq!(state.notify(4, 1), 1);
            });
            notify.join().unwrap();
            wait.join().unwrap();
            assert!(shared.lock().unwrap().waiting.is_empty());
            assert!(waiter.ready.load(Ordering::Relaxed));
        });
    }

    #[test]
    fn notification_selects_requested_count_and_address() {
        explore(|| {
            let first = Arc::new(Waiter::new());
            let second = Arc::new(Waiter::new());
            let other = Arc::new(Waiter::new());
            let mut state = Shared::default();
            state.waiting.entry(4).or_default().extend([first.clone(), second.clone()]);
            state.waiting.entry(8).or_default().push_back(other.clone());
            assert_eq!(state.notify(4, 1), 1);
            assert!(first.ready.load(Ordering::Relaxed));
            assert!(!second.ready.load(Ordering::Relaxed));
            assert!(!other.ready.load(Ordering::Relaxed));
            assert_eq!(state.waiting[&4].len(), 1);
            assert_eq!(state.waiting[&8].len(), 1);
            assert_eq!(state.notify(4, 4), 1);
            assert!(!state.waiting.contains_key(&4));
        });
    }

    #[test]
    #[should_panic(expected = "notification count mismatch")]
    fn deliberate_wrong_count_rejected() {
        explore(|| {
            let mut state = Shared::default();
            state.waiting.entry(4).or_default().push_back(Arc::new(Waiter::new()));
            assert_eq!(state.notify_wrong(4, 1), 1, "notification count mismatch");
        });
    }
}
