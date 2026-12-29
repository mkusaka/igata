use igata_lua_object::{Instance, Limits};

#[test]
fn lua_integer_and_string_helpers() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    for x in 1u32..=4096 {
        let expected = 32 - (x - 1).leading_zeros();
        assert_eq!(vm.export_luaO_ceillog2(x as i32).unwrap(), expected as i32);
    }
    for x in "0123456789abcdefABCDEF".chars() {
        assert_eq!(
            vm.export_luaO_hexavalue(x as i32).unwrap(),
            x.to_digit(16).unwrap() as i32
        );
    }
    for c in ['a', 'é', '鋳', '🦀'] {
        let end = vm.rt.memory.len();
        let n = vm.export_luaO_utf8esc((end - 8) as i32, c as i32).unwrap() as usize;
        assert_eq!(&vm.rt.memory[end - n..end], c.to_string().as_bytes());
    }
}
