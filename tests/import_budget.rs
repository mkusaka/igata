use igata::{Limits, Runtime};
use std::sync::{Arc, Barrier};

fn memory(max_pages: u32) -> Runtime {
    Runtime::new(
        Limits {
            max_pages,
            ..Limits::default()
        },
        1,
        16,
        0,
        0,
    )
    .unwrap()
}

fn imported() -> Runtime {
    let mut rt = memory(16);
    rt.publish_import(false).unwrap();
    rt
}

fn mount(first: &Runtime, second: &Runtime, max_pages: u32) -> Runtime {
    let mut rt = memory(max_pages);
    rt.extra.push(memory(max_pages));
    rt.bind_import(first).unwrap();
    rt.extra[0].bind_import(second).unwrap();
    rt.share_memories(&[]).unwrap();
    rt
}

#[test]
fn an_alias_reserves_one_growth_delta_per_index_until_the_last_instance_drops() {
    let mut host = imported();
    let mut guest = mount(&host, &host, 5);
    let mut second = mount(&host, &host, 7);
    assert_eq!(guest.grow_at(1, 1), 1);
    assert_eq!(second.total_pages(), 4);
    assert_eq!(host.grow(1), u64::from(u32::MAX));
    drop(guest);
    assert_eq!(host.grow(1), 2);
    assert_eq!(second.grow(1), u64::from(u32::MAX));
    drop(second);
    assert_eq!(host.grow(1), 3);
}

#[test]
fn competing_host_buffers_respect_the_shared_guest_budget_in_reverse_index_order() {
    let mut a = imported();
    let mut b = imported();
    let first = mount(&a, &b, 8);
    let second = mount(&b, &a, 7);
    let barrier = Arc::new(Barrier::new(2));
    std::thread::scope(|scope| {
        for host in [&mut a, &mut b] {
            let gate = barrier.clone();
            scope.spawn(move || {
                gate.wait();
                for _ in 0..8 {
                    host.grow(1);
                }
            });
        }
    });
    assert_eq!(first.total_pages(), 7);
    assert_eq!(second.total_pages(), 7);
    drop(second);
    assert_ne!(a.grow(1), u64::from(u32::MAX));
    assert_eq!(b.grow(1), u64::from(u32::MAX));
}
