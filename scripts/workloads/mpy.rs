use igata_guest::{Instance, Limits};

#[test]
fn micropython_interrupt_and_stack() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    vm.export_emscripten_stack_init().unwrap();
    let initial = vm.export_emscripten_stack_get_current().unwrap();
    assert_eq!(initial, 65536);
    assert_eq!(vm.export__emscripten_stack_alloc(17).unwrap(), initial - 32);
    vm.export__emscripten_stack_restore(initial).unwrap();
    assert_eq!(vm.export_emscripten_stack_get_current().unwrap(), initial);
    assert_eq!(vm.export_mp_hal_get_interrupt_char().unwrap(), -1);
    // This pinned module stores the pending exception here. The byte range
    // and object pointer were checked against Node's native WebAssembly API.
    let range = 129788..129792;
    assert_eq!(&vm.rt.memory[range.clone()], &[0, 0, 0, 0]);
    vm.export_mp_sched_keyboard_interrupt().unwrap();
    assert_eq!(&vm.rt.memory[range], &[24, 251, 1, 0]);
}
