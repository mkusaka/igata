use igata_add::{Instance, Limits, bindings::*};

#[test]
fn typed_bindings() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    assert_eq!(call_add(&mut vm, u32::MAX, 2).unwrap(), 1);
    assert_eq!(call_scale(&mut vm, -1.5, 2.0).unwrap(), -3.0);
    call_status(&mut vm, 0).unwrap();
    assert!(matches!(call_status(&mut vm, -42), Err(Error::Status(-42))));
}
