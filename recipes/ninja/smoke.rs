use igata_ninja_example::{Instance, Limits};

#[test]
fn ninja_source_guest() {
    let mut guest = Instance::new((), Limits::default()).unwrap();
    for a in [0u32, 7, 0x8000_0000, u32::MAX] {
        for b in [0u32, 9, u32::MAX] {
            assert_eq!(
                guest.invoke("ninja_mix", &[u64::from(a), u64::from(b)]),
                Ok(vec![u64::from(a.wrapping_mul(23) ^ b)])
            );
        }
    }
}
