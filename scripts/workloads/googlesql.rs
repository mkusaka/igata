//! Allocation-only ABI smoke test, without C++ initialization or SQL evaluation.
use igata_guest::{Instance, Limits};

#[test]
fn independent_allocations() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    for size in [1, 16, 111, 8192] {
        let ptr = vm.export_wasm_alloc(size).unwrap();
        // The same sequence on the pinned module in V8 returns this address.
        assert_eq!(ptr, 36_901_872);
        let range = ptr as usize..(ptr + size) as usize;
        vm.rt.memory[range.clone()].fill(0x5a);
        let other = vm.export_wasm_alloc(4096).unwrap();
        assert_ne!(other, 0);
        vm.rt.memory[other as usize..other as usize + 4096].fill(0xa5);
        assert!(vm.rt.memory[range].iter().all(|&b| b == 0x5a));
        vm.export_wasm_free(other).unwrap();
        vm.export_wasm_free(ptr).unwrap();
    }
}
