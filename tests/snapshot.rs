//! Exercise the same checkpoint code that is embedded in every generated crate.
#![forbid(unsafe_code)]

use igata::{Host, Limits, Runtime, Trap, wasi::Wasi};

pub struct Instance<H: Host> {
    host: H,
    rt: Runtime,
    frames: Vec<(usize, usize, usize)>,
    values: Vec<u64>,
    high: Vec<u64>,
}

include!("../src/snapshot.in");

fn instance() -> Instance<Wasi> {
    let mut rt = Runtime::new(Limits::default(), 1, 4, 1, 8).unwrap();
    rt.globals.push(10);
    rt.elements.push(std::borrow::Cow::Borrowed(&[11, 12]));
    rt.data.push(b"saved");
    rt.memory[0] = 64;
    rt.memory[4] = 1;
    rt.memory[64] = b'A';
    Instance::with_state(rt, Wasi::default().stdin(b"XY".to_vec()))
}

fn io(i: &mut Instance<Wasi>, write: bool) {
    let (name, fd) = if write {
        ("fd_write", 1)
    } else {
        ("fd_read", 0)
    };
    assert_eq!(
        i.host
            .call(
                "wasi_snapshot_preview1",
                name,
                &[fd, 0, 1, 12],
                &mut i.rt.memory
            )
            .unwrap(),
        [0]
    );
}

#[test]
fn checkpoint_covers_memory_globals_tables_segments_and_streams() {
    let mut i = instance();
    io(&mut i, false);
    io(&mut i, true);
    let snap = i.snapshot();
    io(&mut i, false);
    io(&mut i, true);
    assert_eq!(i.host.stdout(), b"XY");
    i.rt.globals[0] = 42;
    i.rt.table[0] = 0;
    i.rt.elements[0] = std::borrow::Cow::Borrowed(&[]);
    i.rt.data[0] = &[];
    i.rt.grow(1);
    i.frames.push((1, 2, 3));
    i.values.push(9);
    i.rt.tick(9).unwrap();
    let fuel = i.rt.limits.fuel;
    i.restore(&snap).unwrap();
    assert_eq!(i.rt.limits.fuel, fuel);
    assert_eq!(i.host.stdout(), b"X");
    assert_eq!(i.rt.memory[64], b'X');
    assert_eq!(i.rt.size(), 1);
    assert_eq!(i.rt.globals[0], 10);
    assert_eq!(i.rt.table[0], u64::MAX);
    assert_eq!(i.rt.elements[0].as_ref(), &[11, 12]);
    assert_eq!(i.rt.data[0], b"saved");
    assert!(i.frames.is_empty() && i.values.is_empty());
    io(&mut i, false);
    assert_eq!(i.rt.memory[64], b'Y');
}

#[test]
fn fork_is_isolated_but_shares_cancellation() {
    let mut i = instance();
    let snap = i.snapshot();
    let mut fork = i.fork();
    fork.rt.memory[64] = b'Z';
    io(&mut fork, true);
    assert_eq!(fork.host.stdout(), b"Z");
    assert!(i.host.stdout().is_empty());
    assert_eq!(i.rt.memory[64], b'A');
    i.rt.limits
        .cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(fork.rt.tick(1), Err(Trap::Cancelled));
    let mut from = Instance::from_snapshot(&snap);
    assert_eq!(from.rt.tick(1), Err(Trap::Cancelled));
    i.restore(&snap).unwrap();
    assert_eq!(i.rt.tick(1), Err(Trap::Cancelled));
}

#[test]
fn oversized_restore_fails_atomically() {
    let mut i = instance();
    let mut other = instance();
    other.rt.grow(1);
    other.rt.memory[64] = 0;
    io(&mut other, true);
    i.rt.limits.max_pages = 1;
    assert_eq!(
        i.restore(&other.snapshot()),
        Err(Trap::ResourceLimitExceeded)
    );
    assert_eq!(i.rt.size(), 1);
    assert_eq!(i.rt.memory[64], b'A');
    assert!(i.host.stdout().is_empty());
}
