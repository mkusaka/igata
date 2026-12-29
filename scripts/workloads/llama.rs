//! Single-thread wllama 2.3.7. Addresses verified against the original module in V8.
use igata_guest::{Instance, Limits};

#[test]
fn aligned_heap_buffers_and_nested_stack_frames() {
    let limits = Limits {
        max_pages: 2048,
        ..Limits::default()
    };
    let mut vm = Instance::new((), limits).unwrap();
    assert_eq!(vm.rt.memory.len(), 128 << 20);
    let initial = vm.export_J().unwrap();
    assert_eq!(initial, 847200);
    let mut buffers = Vec::new();
    for (size, expected) in [
        (1, 847232),
        (16, 847296),
        (17, 847360),
        (64, 847424),
        (4096, 847552),
    ] {
        let ptr = vm.export_E(64, size).unwrap();
        assert_eq!(ptr, expected);
        assert_eq!(ptr % 64, 0);
        let span = ptr as usize..(ptr + size) as usize;
        let tag = buffers.len() as u8 + 1;
        vm.rt.memory[span.clone()].fill(tag);
        buffers.push((span, tag));
    }
    for (size, expected) in [
        (1, 847184),
        (16, 847168),
        (17, 847136),
        (64, 847072),
        (4096, 842976),
    ] {
        assert_eq!(vm.export_I(size).unwrap(), expected);
        assert_eq!(vm.export_J().unwrap(), expected);
        vm.rt.memory[expected as usize..(expected + size) as usize].fill(0x5a);
    }
    vm.export_H(initial).unwrap();
    assert_eq!(vm.export_J().unwrap(), initial);
    for (span, tag) in buffers {
        assert!(vm.rt.memory[span].iter().all(|&byte| byte == tag));
    }
}
