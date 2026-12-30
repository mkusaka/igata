//! Run with `cargo test --release --test snapshot_cost -- --ignored --nocapture`.
#![forbid(unsafe_code)]

use igata::{Host, Limits, Runtime, Trap};
use std::{hint::black_box, sync::Arc, time::Instant};

pub struct Instance<H: Host> {
    host: H,
    rt: Runtime,
    values: Vec<u64>,
    high: Vec<u64>,
    frames: Vec<(usize, usize, usize)>,
}

include!("../src/snapshot.in");

fn measure<T>(run: impl FnOnce() -> T) -> (T, u128) {
    let start = Instant::now();
    let result = black_box(run());
    (result, start.elapsed().as_nanos())
}

#[test]
#[ignore = "opt-in snapshot measurements"]
fn private_snapshot_cost() {
    const WARMUPS: usize = 3;
    const SAMPLES: usize = 101;
    const OPERATIONS: [&str; 3] = ["deep_fork", "checkpoint_clone", "first_write_detach"];
    for pages in [1, 64] {
        let mut runtime = Runtime::new(Limits::default(), pages, pages, 0, 0).unwrap();
        runtime.memory.fill(0x6d);
        let instance = Instance::with_state(runtime, ());
        let checkpoint = instance.snapshot();
        let baseline = checkpoint.private_memory(0).unwrap();
        let bytes = baseline.len();
        assert_eq!(bytes, pages as usize * 65_536);
        let last = bytes - 1;
        let mut samples = [const { Vec::new() }; OPERATIONS.len()];

        // Rotate operation order. Checks, setup and destruction are outside the timers.
        for trial in 0..(WARMUPS + SAMPLES) {
            for offset in 0..OPERATIONS.len() {
                let operation = (trial + offset) % OPERATIONS.len();
                let ns = match operation {
                    0 => {
                        let (fork, ns) = measure(|| black_box(&instance).fork());
                        assert_ne!(fork.rt.memory.as_ptr(), instance.rt.memory.as_ptr());
                        assert_eq!(fork.rt.memory.len(), bytes);
                        assert_eq!(fork.rt.memory[last], 0x6d);
                        ns
                    }
                    1 => {
                        let (clone, ns) = measure(|| black_box(&checkpoint).clone());
                        assert!(Arc::ptr_eq(&clone.rt, &checkpoint.rt));
                        assert_eq!(clone.private_memory(0).unwrap()[last], 0x6d);
                        ns
                    }
                    _ => {
                        let mut branch = checkpoint.clone();
                        assert!(Arc::ptr_eq(&branch.rt, &checkpoint.rt));
                        let (buffer, ns) = measure(|| {
                            let memory = branch.private_memory_mut(0).unwrap();
                            memory[last] = 0x3a;
                            memory.as_ptr()
                        });
                        assert_ne!(buffer, baseline.as_ptr());
                        assert!(!Arc::ptr_eq(&branch.rt, &checkpoint.rt));
                        assert_eq!(branch.private_memory(0).unwrap()[last], 0x3a);
                        assert_eq!(baseline[last], 0x6d);
                        ns
                    }
                };
                if trial >= WARMUPS {
                    samples[operation].push(ns);
                }
            }
        }
        for (operation, mut observed) in OPERATIONS.into_iter().zip(samples) {
            assert_eq!(observed.len(), SAMPLES);
            observed.sort_unstable();
            let percentile = |p: usize| observed[(p * observed.len()).div_ceil(100) - 1];
            println!(
                "snapshot bytes={bytes} operation={operation} samples={SAMPLES} warmups={WARMUPS} \
                 p50_ns={} p95_ns={} p99_ns={}",
                percentile(50),
                percentile(95),
                percentile(99),
            );
        }
    }
}
