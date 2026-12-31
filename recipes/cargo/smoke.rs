use igata_cargo_example::{Instance, Limits};

#[test]
fn cargo_source_guest() {
    let mut guest = Instance::new((), Limits::default()).unwrap();
    for a in [0u32, 1, 0x1234_5678, u32::MAX] {
        for b in [0u32, 9, u32::MAX] {
            assert_eq!(guest.invoke("blend", &[u64::from(a), u64::from(b)]),
                Ok(vec![u64::from(a.rotate_left(7).wrapping_add(b))]));
        }
    }
}
