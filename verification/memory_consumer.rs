//! Ordinary typed-export regression of the exact proved generated memory guest.
#![forbid(unsafe_code)]
use igata_guest::{Instance, Limits, Trap};
fn main() {
    let mut cases = 0;
    for address in [0, 1, 12, 65531, 65532, 65533, -1, i32::MIN] {
        for value in [0, 1, -1, i32::MIN, i32::MAX, 0x1234_5678] {
            for fuel in 0u64..=7 {
                let mut vm = Instance::new((), Limits::default()).unwrap();
                for (i, byte) in vm.rt.memory.iter_mut().enumerate() {
                    *byte = (i as u8).wrapping_mul(197);
                }
                let before = vm.rt.memory.clone();
                let before_globals = vm.rt.globals.clone();
                let pos = address as u32 as usize;
                let in_bounds = pos.checked_add(4).is_some_and(|end| end <= before.len());
                vm.rt.limits.fuel = fuel;
                let result = vm.export_memory_roundtrip(address, value);
                let mut expected = before;
                let (expected_result, expected_fuel) = if fuel < 5 {
                    (Err(Trap::FuelExhausted), fuel)
                } else if !in_bounds {
                    (Err(Trap::MemoryOutOfBounds), fuel - 5)
                } else {
                    expected[pos..pos + 4].copy_from_slice(&(value as u32).to_le_bytes());
                    if fuel == 5 { (Err(Trap::FuelExhausted), 0) }
                    else { (Ok(value), fuel - 6) }
                };
                assert_eq!(result, expected_result, "address {address} value {value} fuel {fuel}");
                assert_eq!(vm.rt.memory, expected);
                assert_eq!(vm.rt.globals, before_globals);
                assert_eq!(vm.rt.limits.fuel, expected_fuel);
                cases += 1;
            }
        }
    }
    println!("memory_roundtrip: {cases} ordinary typed value/state/trap/fuel cases pass");
}
