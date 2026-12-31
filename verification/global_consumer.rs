//! Ordinary typed export check of the exact global proof output.
#![forbid(unsafe_code)]
use igata_guest::{Instance, Limits, Trap};

fn main() {
    for value in [0, 1, -1, i32::MIN, i32::MAX, 0x1234_5678] {
        for fuel in 0u64..=5 {
            let mut vm = Instance::new((), Limits::default()).unwrap();
            assert_eq!(vm.rt.globals[0], 3);
            let before_memory = vm.rt.memory.clone();
            let before_high = vm.rt.high_globals.clone();
            vm.rt.limits.fuel = fuel;
            let actual = vm.export_global_roundtrip(value);
            if fuel >= 4 {
                assert_eq!(actual, Ok(value));
                assert_eq!(vm.rt.limits.fuel, fuel - 4);
            } else {
                assert_eq!(actual, Err(Trap::FuelExhausted));
                assert_eq!(vm.rt.limits.fuel, if fuel < 3 { fuel } else { 0 });
            }
            assert_eq!(vm.rt.globals[0],
                if fuel < 3 { 3 } else { value as u32 as u64 });
            assert_eq!(vm.rt.memory, before_memory);
            assert_eq!(vm.rt.high_globals, before_high);
        }
    }
    println!("global_roundtrip: 36 ordinary typed value/state/fuel cases pass");
}
