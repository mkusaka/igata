use igata_guest::{Instance, Limits, Trap, wasi::Wasi};
use std::time::{Duration, Instant};

#[test]
fn real_pthreads() {
    let limits = Limits {
        deadline: Some(Instant::now() + Duration::from_secs(20)),
        ..Limits::default()
    };
    let mut vm = Instance::new(Wasi::default(), limits)
        .unwrap()
        .into_threaded(4)
        .unwrap();
    let status = vm.invoke("_start", &[]);
    let children = vm.host.join_all();
    assert!(
        matches!(status, Ok(_) | Err(Trap::Exit(0))),
        "guest status {status:?}, children {children:?}"
    );
    children.unwrap();
    assert_eq!(
        vm.host.inner.stdout(),
        b"pthreads: 4 agents, 8192 atomic increments, 110592 protected sum\n"
    );
}
