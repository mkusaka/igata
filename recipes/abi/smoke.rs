use igata_abi::{Host, Instance, Limits, TableCallbackType, Trap, bindings::*};

#[derive(Default)]
struct CallbackHost {
    calls: usize,
}
impl Host for CallbackHost {
    fn validate_import(
        &self,
        module: &str,
        name: &str,
        params: &[&str],
        results: &[&str],
    ) -> Result<(), Trap> {
        match (module, name, params, results) {
            ("test", "plus_two", ["i32"], ["i32"]) | ("test", "zero", [], ["i32"]) => Ok(()),
            _ => Err(Trap::UnknownImport),
        }
    }
    fn call(
        &mut self,
        module: &str,
        name: &str,
        args: &[u64],
        _: &mut [u8],
    ) -> Result<Vec<u64>, Trap> {
        match (module, name, args) {
            ("test", "plus_two", [n]) => {
                self.calls += 1;
                Ok(vec![(*n as u32).wrapping_add(2) as u64])
            }
            ("test", "zero", []) => {
                self.calls += 1;
                Ok(vec![29])
            }
            _ => Err(Trap::UnknownImport),
        }
    }
}

#[test]
fn typed_layout_strings_and_explicit_ownership() {
    let mut vm = Instance::new(CallbackHost::default(), Limits::default()).unwrap();
    assert_eq!(call_pair_size(&mut vm).unwrap(), 12);
    assert_eq!(call_pair_alignment(&mut vm).unwrap(), 4);
    assert_eq!(call_pair_right_offset(&mut vm).unwrap(), 8);
    assert!(Handle_pair_make::new(&mut vm, 0, 256, 0).unwrap().is_none());
    {
        let mut pair = Handle_pair_make::new(&mut vm, 0x01020304, 5, 0x06070809)
            .unwrap()
            .unwrap();
        assert_eq!(pair.call_pair_sum().unwrap(), 0x07090b12);
        pair.with(|guest, ptr| {
            let fields = ptr.bytes(&guest.rt.memory, 12).unwrap();
            assert_eq!(&fields[..4], &0x01020304u32.to_le_bytes());
            assert_eq!(fields[4], 5);
            assert_eq!(&fields[8..12], &0x06070809u32.to_le_bytes());
            assert_eq!(call_pair_live(guest).unwrap(), 1);
        });
    }
    assert_eq!(call_pair_live(&mut vm).unwrap(), 0);
    assert!(call_message(&mut vm, 0).unwrap().is_none());
    let msg = call_message(&mut vm, 1).unwrap().unwrap();
    assert_eq!(msg.c_str(&vm.rt.memory).unwrap().to_bytes(), b"igata");
    let buf = call_buffer(&mut vm).unwrap();
    let input = [1, 2, 3, 4, 5, 6, 7, 14];
    assert_eq!(buf.write(&mut vm.rt.memory, &input), Some(()));
    assert_eq!(buf.bytes(&vm.rt.memory, 8).unwrap(), &input);
    assert_eq!(call_buffer_sum(&mut vm).unwrap(), 42);
    assert_eq!(call_sum_array(&mut vm, buf).unwrap(), 42);
    let end = GuestPtr(u32::try_from(vm.rt.memory.len()).unwrap());
    assert_eq!(end.write(&mut vm.rt.memory, &[0]), None);
    assert_eq!(end.bytes(&vm.rt.memory, 1), None);
    assert_eq!(end.c_str(&vm.rt.memory), None);
    assert_eq!(call_buffer_sum(&mut vm).unwrap(), 42);
}

#[test]
fn explicit_function_table_callbacks_are_not_memory_offsets() {
    let mut vm = Instance::new(CallbackHost::default(), Limits::default()).unwrap();
    // The generated callback types hold table slots, never data pointers.
    let guest_slot = call_guest_callback_slot(&mut vm).unwrap();
    let direct: GuestFnI32ToI32 = call_direct_callback(&mut vm).unwrap();
    assert_eq!(direct.slot(), guest_slot);
    assert!(call_maybe_callback(&mut vm, 0).unwrap().is_none());
    let alias: GuestFnI32ToI32 = call_maybe_callback(&mut vm, 1).unwrap().unwrap();
    assert_eq!(alias.slot(), direct.slot());
    assert_eq!(call_call_alias(&mut vm, alias, 41).unwrap(), 42);
    let zero: GuestFnI32 = call_zero_callback(&mut vm).unwrap();
    assert_eq!(call_call_zero(&mut vm, zero).unwrap(), 17);
    assert_eq!(
        call_call_callback(&mut vm, GuestFnI32ToI32::from_slot(guest_slot), 41).unwrap(),
        42
    );
    let host_slot = u32::try_from(vm.rt.table_grow(u64::MAX, 1)).unwrap();
    assert_eq!(
        vm.install_table_callback(host_slot, "test", "plus_two", TableCallbackType::I32),
        Err(Trap::UnknownImport)
    );
    assert!(matches!(
        call_call_callback(&mut vm, GuestFnI32ToI32::from_slot(host_slot), 40),
        Err(Error::Trap(Trap::UninitializedElement))
    ));
    vm.install_table_callback(host_slot, "test", "plus_two", TableCallbackType::I32ToI32)
        .unwrap();
    assert_eq!(
        call_call_callback(&mut vm, GuestFnI32ToI32::from_slot(host_slot), 40).unwrap(),
        42
    );
    assert_eq!(vm.host.calls, 1);
    assert!(matches!(
        call_call_callback(&mut vm, GuestFnI32ToI32::from_slot(u32::MAX), 40),
        Err(Error::Trap(Trap::TableOutOfBounds))
    ));
    assert_eq!(vm.host.calls, 1);
    let host_zero = u32::try_from(vm.rt.table_grow(u64::MAX, 1)).unwrap();
    vm.install_table_callback(host_zero, "test", "zero", TableCallbackType::I32)
        .unwrap();
    assert_eq!(
        call_call_zero(&mut vm, GuestFnI32::from_slot(host_zero)).unwrap(),
        29
    );
    assert_eq!(vm.host.calls, 2);
}
