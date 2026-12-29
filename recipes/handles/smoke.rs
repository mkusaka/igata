use igata_handles::{Instance, Limits, bindings::*};

#[test]
fn drop_releases_the_instance_resource() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    for initial in [123, 42, u32::MAX] {
        let mut h = Handle_acquire::new(&mut vm, initial).unwrap().unwrap();
        assert_eq!(h.call_get_value().unwrap(), initial);
        h.call_increment(9).unwrap();
        assert_eq!(h.call_get_value().unwrap(), initial.wrapping_add(9));
        h.with(|vm, _| assert_eq!(call_acquire(vm, 0).unwrap(), None));
    }
}
