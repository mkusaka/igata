use igata_cmake_example::{Instance, Limits};

#[test]
fn cmake_source_guest() {
    let mut guest = Instance::new((), Limits::default()).unwrap();
    for a in [0u32, 7, 0x8000_0000, u32::MAX] {
        for b in [0u32, 9, u32::MAX] {
            assert_eq!(
                guest.invoke("cmake_mix", &[u64::from(a), u64::from(b)]),
                Ok(vec![u64::from(a.wrapping_mul(19) ^ b)])
            );
        }
    }
}
