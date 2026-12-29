use igata_guest::{Instance, Limits};

#[test]
fn inflate_repeated_match() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    vm.export__initialize().unwrap();
    let context = vm.export_inflate_new().unwrap();
    // Python zlib.compress(b"igata rust " * 32).
    let stream = [
        120, 156, 203, 76, 79, 44, 73, 84, 40, 42, 45, 46, 81, 200, 28, 101, 82, 159, 9, 0, 29,
        230, 130, 129,
    ];
    let src = vm.export_malloc(stream.len() as i32).unwrap();
    let dst = vm.export_malloc(512).unwrap();
    assert_eq!(vm.export_inflate_init(context).unwrap(), 0);
    vm.rt.memory[src as usize..src as usize + stream.len()].copy_from_slice(&stream);
    let status = vm
        .export_inflate_process(context, src, stream.len() as i32, dst, 512, 4)
        .unwrap();
    assert_eq!(status, (1 << 24) | 352);
    assert_eq!(vm.export_inflate_last_consumed(context).unwrap(), 24);
    assert_eq!(
        &vm.rt.memory[dst as usize..dst as usize + 352],
        b"igata rust ".repeat(32)
    );
    assert_eq!(vm.export_inflate_end(context).unwrap(), 0);
}
