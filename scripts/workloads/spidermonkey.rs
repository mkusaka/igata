use igata_guest::{Instance, Limits, Trap};

#[test]
fn starlingmonkey_core_abi_matches_v8() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    assert_eq!(vm.rt.memory.len(), 37 * 65536);
    let reference = include_str!("reference.txt");
    assert_eq!(reference.lines().count(), 3072);
    for line in reference.lines() {
        let mut fields = line.split_ascii_whitespace();
        let name = fields.next().unwrap();
        let mut number = || fields.next().unwrap().parse::<u64>().unwrap();
        let (argc, input, result, expected) = (number(), number(), number(), number());
        let offset = 4096 + (argc as usize + 1) * 8;
        vm.rt.memory[offset..offset + 8].copy_from_slice(&input.to_le_bytes());
        assert_eq!(
            vm.invoke(name, &[0, argc, 4096]),
            Ok(vec![result]),
            "{line}"
        );
        assert_eq!(&vm.rt.memory[4096..4104], &expected.to_le_bytes(), "{line}");
    }
    for kind in ["i32", "f32", "f64"] {
        let name = format!("coreabi_sample_{kind}");
        assert_eq!(vm.invoke(&name, &[0, 0, 4096]), Err(Trap::Unreachable));
        assert_eq!(
            vm.invoke(&name, &[0, 4, u32::MAX.into()]),
            Err(Trap::MemoryOutOfBounds)
        );
    }
}
