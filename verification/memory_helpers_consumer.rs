//! Ordinary finite checks for the generated artifact from the helper proof.
//! These are execution regressions, not proof of native load/store lowering.
use igata_guest::{Instance, Limits, Runtime, Trap};

fn main() {
    let mut cases = 0;
    for offset in [0u64, 1, 65532, 65533, u32::MAX as u64] {
        for value in [0u32, 0x1234_5678, u32::MAX] {
            let mut instance = Instance::new((), Limits::default()).unwrap();
            instance.rt.memory.fill(0x5a);
            let mut expected = instance.rt.memory.clone();
            let result = instance.invoke("memory_roundtrip", &[offset, value.into()]);
            if let Some(region) = expected
                .get_mut(offset as usize..)
                .and_then(|tail| tail.get_mut(..4))
            {
                region.copy_from_slice(&value.to_le_bytes());
                assert_eq!(result, Ok(vec![u64::from(value)]));
            } else {
                assert_eq!(result, Err(Trap::MemoryOutOfBounds));
            }
            assert_eq!(instance.rt.memory, expected);
            cases += 1;
        }
    }
    for (address, offset, len, valid) in [
        (0u64, 2u64, 2usize, true),
        (2, 1, 1, true),
        (4, 0, 0, true),
        (4, 0, 1, false),
        (0, 0, usize::MAX, false),
        (u64::MAX, 1, 0, false),
    ] {
        let mut memory = [1u8, 2, 3, 4];
        let mut expected = memory;
        let result = Runtime::checked_window(&mut memory, address, offset, len);
        if valid {
            let start = (address + offset) as usize;
            let region = result.unwrap();
            assert_eq!(region, &expected[start..start + len]);
            region.fill(0x7a);
            expected[start..start + len].fill(0x7a);
        } else {
            assert_eq!(result, Err(Trap::MemoryOutOfBounds));
        }
        assert_eq!(memory, expected);
        cases += 1;
    }
    assert_eq!(cases, 21);
    println!("ordinary memory helper and roundtrip cases: {cases}");
}
