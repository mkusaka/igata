// Exercise a real Emscripten module's global initialization, imported
// memory and table, and selected libc exports without an Emscripten runtime.
use igata_guest::{Host, Instance, Limits, Trap};

struct Env;
impl Host for Env {
    fn global(&mut self, module: &str, name: &str) -> Result<u64, Trap> {
        Ok(match (module, name) {
            ("env", "__memory_base") => 1024,
            ("env", "__table_base") => 0,
            ("env", "tempDoublePtr") => 32,
            ("env", "DYNAMICTOP_PTR") => 64,
            ("global", "NaN") => f64::NAN.to_bits(),
            ("global", "Infinity") => f64::INFINITY.to_bits(),
            _ => return Err(Trap::UnknownImport),
        })
    }
    fn call(&mut self, _: &str, _: &str, _: &[u64], _: &mut [u8]) -> Result<Vec<u64>, Trap> {
        Err(Trap::UnknownImport)
    }
}
#[test]
fn emscripten_memory() {
    let mut vm = Instance::new(Env, Limits::default()).unwrap();
    assert_eq!(vm.export__llvm_bswap_i32(0x12345678).unwrap(), 0x78563412);
    for len in [0, 1, 7, 16, 31, 64, 127, 256] {
        assert_eq!(vm.export__memset(65539, 0x42, len).unwrap(), 65539);
        assert_eq!(vm.export__memcpy(70001, 65539, len).unwrap(), 70001);
        assert!(
            vm.rt.memory[70001..70001 + len as usize]
                .iter()
                .all(|b| *b == 0x42)
        );
    }
}
