//! Bounded single-owner Reply model. Exact lock / complete / poll bodies are
//! extracted at build time; only the surrounding synchronization and types
//! are modeled. No native executor, wait, cancellation or guest proof.
#![forbid(unsafe_code)]

use loom::{
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};
use std::{pin::Pin, task::Poll};

#[derive(Debug, PartialEq, Eq)]
enum Trap {
    Marker,
}

fn ok() -> Response {
    Ok(vec![42])
}
fn trap() -> Response {
    Err(Trap::Marker)
}

// A wake records invocation, not executor progress. Clone/drop observations
// distinguish the registered model copy from the caller's initial handle.
struct Probe {
    wakes: AtomicUsize,
    clones: AtomicUsize,
    drops: AtomicUsize,
}
impl Probe {
    fn new() -> Self {
        Self {
            wakes: AtomicUsize::new(0),
            clones: AtomicUsize::new(0),
            drops: AtomicUsize::new(0),
        }
    }
    fn wakes(&self) -> usize {
        self.wakes.load(Ordering::SeqCst)
    }
    fn copies(&self, clones: usize, drops: usize) {
        assert_eq!(self.clones.load(Ordering::SeqCst), clones);
        assert_eq!(self.drops.load(Ordering::SeqCst), drops);
    }
}
struct Waker {
    probe: Arc<Probe>,
    registered_copy: bool,
}
impl Clone for Waker {
    fn clone(&self) -> Self {
        self.probe.clones.fetch_add(1, Ordering::SeqCst);
        Self {
            probe: self.probe.clone(),
            registered_copy: true,
        }
    }
}
impl Drop for Waker {
    fn drop(&mut self) {
        if self.registered_copy {
            self.probe.drops.fetch_add(1, Ordering::SeqCst);
        }
    }
}
impl Waker {
    fn wake(self) {
        self.probe.wakes.fetch_add(1, Ordering::SeqCst);
    }
}
struct Context<'a>(&'a Waker);
impl Context<'_> {
    fn waker(&self) -> &Waker {
        self.0
    }
}

#[derive(Default)]
struct State {
    result: Option<Response>,
    waker: Option<Waker>,
}
struct Reply {
    state: Mutex<State>,
    ready: Condvar,
}
struct CallFuture(Arc<Reply>);

include!(concat!(env!("OUT_DIR"), "/actual_reply.rs"));

fn setup() -> (Arc<Reply>, CallFuture) {
    let reply = Arc::new(Reply {
        state: Mutex::new(State::default()),
        ready: Condvar::new(),
    });
    (reply.clone(), CallFuture(reply))
}
fn make_waker() -> (Waker, Arc<Probe>) {
    let probe = Arc::new(Probe::new());
    (
        Waker {
            probe: probe.clone(),
            registered_copy: false,
        },
        probe,
    )
}
fn poll(future: &mut CallFuture, waker: &Waker) -> Poll<Response> {
    Pin::new(future).poll(&mut Context(waker))
}
fn drained(reply: &Reply) {
    let state = lock(&reply.state);
    assert!(state.result.is_none(), "response not consumed");
    assert!(state.waker.is_none(), "registration not drained");
}
fn explore(f: impl Fn() + Send + Sync + 'static) {
    let mut model = loom::model::Builder::new();
    model.max_threads = 3;
    model.max_branches = 1000;
    model.max_permutations = None;
    model.preemption_bound = None;
    model.max_duration = None;
    model.checkpoint_file = None;
    model.expect_explicit_explore = false;
    model.check(f);
}

mod pa {
    use super::*;

    #[test]
    fn race() {
        explore(|| {
            let (reply, future) = setup();
            let (waker, probe) = make_waker();
            let producer_reply = reply.clone();
            let producer = thread::spawn(move || producer_reply.complete(ok()));
            // The poller owns the future. Main does not poll until both
            // threads join; no concurrent polling of a single future.
            let consumer = thread::spawn(move || {
                let mut future = future;
                let first = poll(&mut future, &waker);
                (future, waker, first)
            });
            producer.join().unwrap();
            let (mut future, waker, first) = consumer.join().unwrap();
            match first {
                Poll::Ready(value) => {
                    assert_eq!(value, ok());
                    assert_eq!(probe.wakes(), 0);
                    probe.copies(1, 1);
                }
                Poll::Pending => {
                    assert_eq!(probe.wakes(), 1);
                    assert_eq!(poll(&mut future, &waker), Poll::Ready(ok()));
                    probe.copies(2, 2);
                    assert_eq!(probe.wakes(), 1);
                }
            }
            drained(&reply);
        });
    }

    #[test]
    fn complete_first() {
        explore(|| {
            let (reply, mut future) = setup();
            let (waker, probe) = make_waker();
            reply.complete(trap());
            assert_eq!(poll(&mut future, &waker), Poll::Ready(trap()));
            assert_eq!(probe.wakes(), 0);
            probe.copies(1, 1);
            drained(&reply);
        });
    }
}

mod pb {
    use super::*;

    #[test]
    fn register_first() {
        explore(|| {
            let (reply, mut future) = setup();
            let (waker, probe) = make_waker();
            assert_eq!(poll(&mut future, &waker), Poll::Pending);
            assert_eq!(probe.wakes(), 0);
            probe.copies(1, 0);
            reply.complete(ok());
            assert_eq!(probe.wakes(), 1);
            probe.copies(1, 1);
            assert_eq!(poll(&mut future, &waker), Poll::Ready(ok()));
            probe.copies(2, 2);
            assert_eq!(probe.wakes(), 1);
            drained(&reply);
        });
    }

    #[test]
    fn replacement() {
        explore(|| {
            let (reply, mut future) = setup();
            let (old, old_probe) = make_waker();
            let (new, new_probe) = make_waker();
            assert_eq!(poll(&mut future, &old), Poll::Pending);
            old_probe.copies(1, 0);
            assert_eq!(poll(&mut future, &new), Poll::Pending);
            old_probe.copies(1, 1);
            new_probe.copies(1, 0);
            assert_eq!(old_probe.wakes(), 0);
            assert_eq!(new_probe.wakes(), 0);
            reply.complete(trap());
            assert_eq!(old_probe.wakes(), 0);
            assert_eq!(new_probe.wakes(), 1);
            new_probe.copies(1, 1);
            assert_eq!(poll(&mut future, &new), Poll::Ready(trap()));
            new_probe.copies(2, 2);
            assert_eq!(new_probe.wakes(), 1);
            drained(&reply);
        });
    }
}

// Negative controls are actual failing tests, never should_panic tests.
// The receipt runs exactly one ignored test per invocation and requires
// the specific assertion and nonzero Cargo exit, not an arbitrary panic.
mod negative {
    use super::*;

    #[test]
    #[ignore = "intentional failing control; invoke individually"]
    fn lost_wake() {
        explore(|| {
            let (reply, mut future) = setup();
            let (waker, probe) = make_waker();
            assert_eq!(poll(&mut future, &waker), Poll::Pending);
            reply.complete_without_wake(ok());
            assert_eq!(probe.wakes(), 1, "REPLY_MUTANT_LOST_WAKE");
        });
    }

    #[test]
    #[ignore = "intentional failing control; invoke individually"]
    fn wrong_value() {
        explore(|| {
            let (reply, mut future) = setup();
            let (waker, _probe) = make_waker();
            reply.complete(ok());
            let found = Pin::new(&mut future).poll_wrong_value(&mut Context(&waker));
            assert_eq!(found, Poll::Ready(ok()), "REPLY_MUTANT_WRONG_VALUE");
        });
    }

    #[test]
    #[ignore = "intentional failing control; invoke individually"]
    fn stale_waker() {
        explore(|| {
            let (reply, mut future) = setup();
            let (old, _old_probe) = make_waker();
            let (new, new_probe) = make_waker();
            assert_eq!(poll(&mut future, &old), Poll::Pending);
            assert_eq!(
                Pin::new(&mut future).poll_keeps_first(&mut Context(&new)),
                Poll::Pending
            );
            reply.complete(ok());
            assert_eq!(new_probe.wakes(), 1, "REPLY_MUTANT_STALE_WAKER");
        });
    }
}
