//! The DOT layout and core SVG plugins are embedded in this pinned guest.
use igata_guest::{Instance, Limits, wasi::Wasi};

type Vm = Instance<Wasi>;
fn put(vm: &mut Vm, text: &str) -> i32 {
    let n = text.len();
    let p = vm.export_malloc(i32::try_from(n + 1).unwrap()).unwrap();
    assert_ne!(p, 0);
    let start = p as u32 as usize;
    vm.rt.memory[start..start + n].copy_from_slice(text.as_bytes());
    vm.rt.memory[start + n] = 0;
    p
}
fn read(vm: &Vm, p: i32) -> u32 {
    let start = p as u32 as usize;
    u32::from_le_bytes(vm.rt.memory[start..start + 4].try_into().unwrap())
}

#[test]
fn render_dot_graphs() {
    for (input, svg) in [
        (include_str!("0.dot"), include_bytes!("0.svg").as_slice()),
        (include_str!("1.dot"), include_bytes!("1.svg").as_slice()),
        (include_str!("2.dot"), include_bytes!("2.svg").as_slice()),
    ] {
        let host = Wasi::builder().clock(|_| Some(1_000_000_000)).build();
        let mut vm = Instance::new(
            host,
            Limits {
                fuel: 1_000_000_000,
                ..Limits::default()
            },
        )
        .unwrap();
        vm.export___wasm_call_ctors().unwrap();
        let ctx = vm.export_gvContext().unwrap();
        assert_ne!(ctx, 0);
        // Addresses of the two global plugin descriptors are verified in V8.
        for ptr in [362_208, 363_648] {
            vm.export_gvAddLibrary(ctx, ptr).unwrap();
        }
        let source = put(&mut vm, input);
        let graph = vm.export_agmemread(source).unwrap();
        assert_ne!(graph, 0);
        let layout = put(&mut vm, "dot");
        assert_eq!(vm.export_gvLayout(ctx, graph, layout).unwrap(), 0);
        let slot = vm.export_malloc(8).unwrap();
        assert_ne!(slot, 0);
        let format = put(&mut vm, "svg");
        assert_eq!(
            vm.export_gvRenderData(ctx, graph, format, slot, slot + 4)
                .unwrap(),
            0
        );
        let ptr = read(&vm, slot) as usize;
        let len = read(&vm, slot + 4) as usize;
        assert_ne!(ptr, 0);
        assert_eq!(
            std::str::from_utf8(&vm.rt.memory[ptr..ptr + len]).unwrap(),
            std::str::from_utf8(svg).unwrap()
        );
        vm.export_gvFreeRenderData(ptr as i32).unwrap();
        assert_eq!(vm.export_gvFreeLayout(ctx, graph).unwrap(), 0);
        assert_eq!(vm.export_agclose(graph).unwrap(), 0);
        assert_eq!(vm.export_gvFreeContext(ctx).unwrap(), 0);
        for p in [source, layout, slot, format] {
            vm.export_free(p).unwrap();
        }
        assert!(vm.host.stderr().is_empty());
    }
}
