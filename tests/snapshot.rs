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

#[test]
fn restore_rejects_saved_table_and_heap_above_live_limits() {
    let mut source = instance();
    source.rt.add_table(1, 1).unwrap();
    source.rt.globals[0] = source.rt.heap.array_new(0, 42, 16).unwrap();
    source.rt.memory[64] = b'B';
    io(&mut source, true);
    let saved = source.snapshot();

    let mut live = instance();
    let live_object = live.rt.heap.array_new(0, 0, 2).unwrap();
    live.rt.globals[0] = live_object;
    live.rt.table[0] = 11;
    io(&mut live, true);
    let used = live.rt.heap.used_values();
    let fuel = live.rt.limits.fuel;
    for (max_table, max_stack_values) in [(1, source.rt.heap.used_values()), (2, used)] {
        live.rt.limits.max_table = max_table;
        live.rt.limits.max_stack_values = max_stack_values;
        assert_eq!(live.restore(&saved), Err(Trap::ResourceLimitExceeded));
        assert_eq!(live.rt.total_table_entries(), 1);
        assert_eq!(live.rt.table[0], 11);
        assert_eq!(live.rt.globals[0], live_object);
        assert_eq!(live.rt.heap.used_values(), used);
        assert_eq!(live.rt.heap.array_get(live_object, 0), Ok(0));
        assert_eq!(live.rt.memory[64], b'A');
        assert_eq!(live.host.stdout(), b"A");
        assert_eq!(live.rt.limits.fuel, fuel);
        assert_eq!(live.rt.limits.max_table, max_table);
        assert_eq!(live.rt.limits.max_stack_values, max_stack_values);
    }
}

#[test]
fn restore_keeps_live_absolute_deadline() {
    let mut expired = instance();
    let deadline = std::time::Instant::now();
    expired.rt.limits.deadline = Some(deadline);
    let mut unlimited = instance();
    let saved = unlimited.snapshot();

    expired.restore(&saved).unwrap();
    assert_eq!(expired.rt.limits.deadline, Some(deadline));
    assert_eq!(expired.rt.tick(0), Err(Trap::DeadlineExceeded));

    unlimited.restore(&expired.snapshot()).unwrap();
    assert_eq!(unlimited.rt.limits.deadline, None);
    assert_eq!(unlimited.rt.tick(0), Ok(()));
}

#[test]
fn restore_preserves_live_request_cancellation() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    let mut source = instance();
    let stale = Arc::new(AtomicBool::new(false));
    source.rt.set_request_cancel(Some(stale.clone()));
    let saved = source.snapshot();

    let mut live = instance();
    let current = Arc::new(AtomicBool::new(true));
    live.rt.set_request_cancel(Some(current.clone()));
    live.restore(&saved).unwrap();
    assert_eq!(live.rt.tick(0), Err(Trap::Cancelled));

    current.store(false, Ordering::Relaxed);
    stale.store(true, Ordering::Relaxed);
    assert_eq!(live.rt.tick(0), Ok(()));

    live.rt.set_request_cancel(None);
    live.restore(&saved).unwrap();
    assert_eq!(live.rt.tick(0), Ok(()));
}

#[test]
fn cloned_checkpoints_copy_private_state_only_on_mutation() {
    use std::sync::Arc;

    let mut original = instance();
    original.rt.extra.push(instance().rt);
    let bytes = original.rt.memory.as_ptr();
    let saved = original.into_snapshot();
    assert_eq!(saved.private_memory(0).unwrap().as_ptr(), bytes);
    let mut branch = saved.clone();
    assert!(Arc::ptr_eq(&saved.rt, &branch.rt));
    assert!(branch.private_memory_mut(usize::MAX).is_none());
    assert!(Arc::ptr_eq(&saved.rt, &branch.rt));
    branch.private_memory_mut(1).unwrap()[64] = b'B';
    assert!(!Arc::ptr_eq(&saved.rt, &branch.rt));
    assert_eq!(saved.private_memory(1).unwrap()[64], b'A');
    let branch_bytes = branch.private_memory(0).unwrap().as_ptr();
    branch.private_memory_mut(0).unwrap()[64] = b'C';
    let mut resumed = branch.into_instance();
    assert_eq!(resumed.rt.memory.as_ptr(), branch_bytes);
    assert_eq!(resumed.rt.memory[64], b'C');
    assert_eq!(resumed.rt.extra[0].memory[64], b'B');
    io(&mut resumed, true);
    assert_eq!(resumed.host.stdout(), b"C");
    let baseline = saved.into_instance();
    assert_eq!(baseline.rt.memory.as_ptr(), bytes);
    assert_eq!(baseline.rt.memory[64], b'A');
    assert!(baseline.host.stdout().is_empty());
    let token = &baseline.rt.limits.cancel;
    assert!(Arc::ptr_eq(&resumed.rt.limits.cancel, token));
}

#[test]
fn consuming_one_of_two_snapshots_isolates_writes_and_preserves_shared_memory() {
    let mut original = instance();
    original.rt.extra.push(instance().rt);
    original.rt.share_memories(&[1]).unwrap();
    let saved = original.into_snapshot();
    let mut copy = saved.clone();
    assert!(copy.private_memory(1).is_none());
    assert!(copy.private_memory_mut(1).is_none());
    assert!(std::sync::Arc::ptr_eq(&saved.rt, &copy.rt));
    let mut active = copy.into_instance();
    active.rt.memory[64] = b'B';
    let shared = active.rt.shared_memory(1).unwrap();
    shared.with_bytes(|m| m[64] = b'C');
    let other = saved.into_instance();
    assert_eq!(other.rt.memory[64], b'A');
    let peer = other.rt.shared_memory(1).unwrap();
    peer.with_bytes(|m| assert_eq!(m[64], b'C'));
}

#[test]
fn empty_buffer_access_keeps_the_checkpoint_shared() {
    let rt = Runtime::new(Limits::default(), 0, 0, 0, 0).unwrap();
    let saved = Instance::with_state(rt, ()).into_snapshot();
    let mut branch = saved.clone();
    assert!(branch.private_memory_mut(0).unwrap().is_empty());
    assert!(std::sync::Arc::ptr_eq(&saved.rt, &branch.rt));
}

#[test]
fn consuming_round_trip_allows_a_non_clone_host() {
    struct Local(std::cell::Cell<u32>);
    impl Host for Local {
        fn call(
            &mut self,
            _module: &str,
            _name: &str,
            _arguments: &[u64],
            _memory: &mut [u8],
        ) -> Result<Vec<u64>, Trap> {
            Err(Trap::UnknownImport)
        }
    }

    fn shared_runtime<T: Send + Sync>() {}
    fn transferable<T: Send>() {}
    shared_runtime::<Runtime>();
    transferable::<Snapshot<Local>>();
    let vm = Instance::with_state(instance().rt, Local(std::cell::Cell::new(17)));
    let restored = vm.into_snapshot().into_instance();
    assert_eq!(restored.host.0.get(), 17);
}

#[test]
fn restored_imported_memory_growth_obeys_live_page_limit() {
    let mut host = Runtime::new(Limits::default(), 1, 4, 0, 0).unwrap();
    host.publish_import(true).unwrap();

    let mut live = instance();
    let mut imported = Runtime::new(Limits::default(), 1, 4, 0, 0).unwrap();
    imported.bind_import(&host).unwrap();
    live.rt.extra.push(imported.clone());
    live.rt.extra.push(imported);
    live.rt.share_memories(&[]).unwrap();
    let saved = live.snapshot();

    live.rt.limits.max_pages = 4;
    live.restore(&saved).unwrap();
    assert_eq!(live.rt.total_pages(), 3);
    assert_eq!(live.rt.grow_at(1, 1), u64::from(u32::MAX));
    assert_eq!(live.rt.total_pages(), 3);
    assert_eq!(host.size(), 1);

    live.rt.limits.max_pages = 5;
    assert_eq!(live.rt.grow_at(1, 1), 1);
    assert_eq!(live.rt.total_pages(), 5);
    assert_eq!(host.size(), 2);
}

#[test]
fn primary_growth_accounts_for_all_private_memories() {
    for (wide, failed) in [(false, u64::from(u32::MAX)), (true, u64::MAX)] {
        let mut rt = Runtime::with_layout(Limits::default(), (1, 4), (0, 0), wide, 16).unwrap();
        rt.extra.push(instance().rt);
        rt.limits.max_pages = 3;
        assert_eq!(rt.grow(1), 1);
        assert_eq!(rt.total_pages(), 3);
        assert_eq!(rt.grow(1), failed);
        assert_eq!(rt.grow_at(0, 1), failed);
        assert_eq!(rt.grow_at(1, 1), u64::from(u32::MAX));
        assert_eq!(rt.grow(0), 2);
        assert_eq!(rt.total_pages(), 3);
        assert_eq!(rt.extra[0].memory[64], b'A');
    }
}
