use igata_autotools_example::{Instance, Limits};

#[test]
fn autotools_source_guest() {
    let mut guest = Instance::new((), Limits::default()).unwrap();
    for a in [0u32, 7, 0x8000_0000, u32::MAX] {
        for b in [0u32, 9, u32::MAX] {
            assert_eq!(
                guest.invoke("autotools_mix", &[u64::from(a), u64::from(b)]),
                Ok(vec![u64::from(a.wrapping_mul(31) ^ b)])
            );
        }
    }
}
