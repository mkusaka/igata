use igata::{Limits, Runtime, Trap};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

fn shared() -> Runtime {
    let mut rt = Runtime::new(Limits::default(), 1, 4, 0, 0).unwrap();
    rt.share_memories(&[0]).unwrap();
    rt
}

#[test]
fn wait_checks_interrupts_before_immediate_results() {
    use std::sync::atomic::Ordering;

    let mut rt = shared();
    rt.limits.fuel = 0;
    for width in [4, 8] {
        for expected in [0, 1] {
            rt.limits.cancel.store(true, Ordering::Relaxed);
            assert_eq!(
                rt.atomic_wait(0, width, 0, 0, expected, 0),
                Err(Trap::Cancelled)
            );
            rt.limits.cancel.store(false, Ordering::Relaxed);
            rt.limits.deadline = Some(Instant::now());
            assert_eq!(
                rt.atomic_wait(0, width, 0, 0, expected, 0),
                Err(Trap::DeadlineExceeded)
            );
            rt.limits.deadline = None;
            let status = if expected == 0 { 2 } else { 1 };
            assert_eq!(rt.atomic_wait(0, width, 0, 0, expected, 0), Ok(status));
        }
    }
    assert_eq!(rt.limits.fuel, 0);
    assert_eq!(rt.atomic_notify(0, 0, 1), Ok(0));
}

#[test]
fn shared_operations_match_private_bytes_for_all_widths_and_orders() {
    let mut a = shared();
    let mut b = Runtime::new(Limits::default(), 1, 4, 0, 0).unwrap();
    let mut seed = 17u64;
    for width in 0..7 {
        let base = width + 0x10;
        for pass in 0..40 {
            for action in [2, 2, 2, 0, 1, 3, 4, 5, 6, 7, 8, 8, 0] {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let arg = if action == 8 && pass % 2 == 0 {
                    b.atomic(base, 0, 0, 0, 0).unwrap()
                } else {
                    seed
                };
                let op = base + 7 * action;
                let trips = if action >= 2 { 17 } else { 1 };
                let actual = if trips == 1 {
                    a.atomic(op, 0, 0, arg, !seed)
                } else {
                    a.atomic_repeat(op, 0, 0, arg, !seed, trips)
                };
                let mut expected = Ok(0);
                for _ in 0..trips {
                    expected = b.atomic(op, 0, 0, arg, !seed);
                }
                assert_eq!(actual, expected);
            }
            assert_eq!(a.load(0x29, 0, 0), b.load(0x29, 0, 0));
        }
    }
    assert_eq!(a.atomic(0x1e, 1, 0, 0, 0), Err(Trap::UnalignedAtomic));
    assert_eq!(a.atomic(0x1e, 65536, 0, 0, 0), Err(Trap::MemoryOutOfBounds));
}

#[test]
fn overlapping_widths_growth_wait_and_host_access_observe_the_same_bytes() {
    let mut rt = shared();
    let mut agent = rt.clone();
    let memory = rt.shared_memory(0).unwrap();
    rt.atomic_repeat(0x1f, 0, 0, 1 << 32, 0, 5).unwrap();
    assert_eq!(agent.atomic(0x1e, 4, 0, 3, 0), Ok(5));
    assert_eq!(agent.atomic(0x1e, 4, 0, 3, 0), Ok(8));
    assert_eq!(rt.atomic_wait(0, 4, 4, 0, 11, 0), Ok(2));
    memory.with_bytes(|b| b[4] = 45);
    rt.atomic_repeat(0x20, 4, 0, 1, 0, 4).unwrap();
    assert_eq!(agent.grow(1), 1);
    assert_eq!(agent.load(0x29, 0, 0), Ok(49 << 32));
    agent.store(0x36, 4, 0, 11).unwrap();
    assert_eq!(rt.atomic(0x10, 4, 0, 0, 0), Ok(11));
}

#[test]
fn contended_fetch_add_returns_each_preceding_value_once() {
    let rt = shared();
    let mut values = std::thread::scope(|scope| {
        let handles = (0..8)
            .map(|_| {
                let mut agent = rt.clone();
                scope.spawn(move || {
                    (0..4096)
                        .map(|_| agent.atomic_repeat(0x1e, 0, 0, 1, 0, 1).unwrap())
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    values.sort_unstable();
    assert!(values.iter().copied().eq(0..32768));
    assert_eq!(rt.load(0x28, 0, 0), Ok(32768));
}

#[test]
fn overlapping_agents_and_host_bytes_are_serialized_without_losing_updates() {
    let rt = shared();
    let gate = Arc::new(Barrier::new(6));
    std::thread::scope(|scope| {
        for i in 0..6 {
            let mut agent = rt.clone();
            let gate = gate.clone();
            scope.spawn(move || {
                gate.wait();
                for _ in 0..1024 {
                    match i {
                        0 | 1 => {
                            agent.atomic_repeat(0x1f, 0, 0, 1, 0, 64).unwrap();
                        }
                        2 | 3 => {
                            agent.atomic_repeat(0x1e, 0, 0, 1, 0, 16).unwrap();
                        }
                        4 => {
                            agent.atomic(0x1e, 0, 0, 1, 0).unwrap();
                        }
                        _ => agent.with_memory_mut(|m| {
                            let old = u32::from_le_bytes(m[..4].try_into().unwrap());
                            m[..4].copy_from_slice(&(old + 1).to_le_bytes());
                        }),
                    }
                }
            });
        }
    });
    assert_eq!(rt.load(0x29, 0, 0), Ok((128 + 32 + 2) * 1024));
}

fn round<const FETCH: bool>(agents: usize, pattern: u64) -> Duration {
    let rt = shared();
    let gate = Arc::new(Barrier::new(agents + 1));
    let count = 1048576 / agents;
    let elapsed = std::thread::scope(|scope| {
        for k in 0..agents {
            let mut agent = rt.clone();
            let start = gate.clone();
            scope.spawn(move || {
                start.wait();
                start.wait();
                for i in 0..count / 64 {
                    let addr = match pattern {
                        0 => 0,
                        1 => k as u64 * 64,
                        _ => i as u64 % 1024 * 4,
                    };
                    if FETCH {
                        std::hint::black_box(agent.atomic_repeat(0x1e, addr, 0, 1, 0, 64).unwrap());
                    } else {
                        for _ in 0..64 {
                            let old = agent.with_memory_mut(|mem| {
                                let b = &mut mem[addr as usize..][..4];
                                let old = u32::from_le_bytes(b.try_into().unwrap());
                                b.copy_from_slice(&old.wrapping_add(1).to_le_bytes());
                                old as u64
                            });
                            std::hint::black_box(old);
                        }
                    }
                }
                start.wait();
            });
        }
        gate.wait();
        let start = Instant::now();
        gate.wait();
        gate.wait();
        start.elapsed()
    });
    let total = rt.with_memory(|m| {
        m.as_chunks::<4>()
            .0
            .iter()
            .map(|&s| u32::from_le_bytes(s))
            .sum::<u32>()
    });
    assert_eq!(total as usize, agents * count);
    elapsed
}

#[test]
#[ignore = "release hardware contention microbenchmark"]
fn shared_rmw_cost() {
    for (agents, pattern) in [(1, 0), (2, 0), (4, 0), (8, 0), (4, 1), (1, 2), (4, 2)] {
        let mut locked = Vec::new();
        let mut fetch = Vec::new();
        for i in 0..7 {
            if i % 2 == 0 {
                locked.push(round::<false>(agents, pattern));
                fetch.push(round::<true>(agents, pattern));
            } else {
                fetch.push(round::<true>(agents, pattern));
                locked.push(round::<false>(agents, pattern));
            }
        }
        locked.sort();
        fetch.sort();
        println!(
            "RMW {agents} agents pattern {pattern} locked {:?} fetch {:?}",
            locked[3], fetch[3]
        );
    }
}
