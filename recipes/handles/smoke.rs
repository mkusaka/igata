use igata_handles::{Instance, Limits, bindings::*};

#[test]
fn drop_releases_the_instance_resource() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    for _ in 0..3 {
        let mut h = Handle_acquire::new(&mut vm).unwrap().unwrap();
        h.with(|vm, ptr| {
            assert_eq!(call_get_value(vm, ptr).unwrap(), 123);
            assert_eq!(call_acquire(vm).unwrap(), None);
        });
    }
}
