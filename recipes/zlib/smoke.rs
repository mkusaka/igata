use igata_adler32::{Instance, Limits};

#[test]
fn adler32_reference_vectors() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    assert_eq!(vm.export_adler32(0, 0, 0).unwrap(), 1);
    let input = b"Wikipedia";
    let offset = vm.rt.memory.len() - input.len();
    vm.rt.memory[offset..].copy_from_slice(input);
    assert_eq!(
        vm.export_adler32(1, offset as i32, input.len() as i32)
            .unwrap(),
        0x11e60398
    );
}
