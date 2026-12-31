use igata_custom_example::{Instance, Limits};

#[test]
fn custom_source_guest() {
    let mut guest = Instance::new((), Limits::default()).unwrap();
    for a in [0u32, 7, 0x8123_4567, u32::MAX] {
        for b in [0u32, 11, u32::MAX] {
            assert_eq!(guest.invoke("custom_mix", &[u64::from(a), u64::from(b)]),
                Ok(vec![u64::from((a ^ b).wrapping_mul(17))]));
        }
    }
}
