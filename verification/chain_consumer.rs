//! Ordinary consumer of the generated crate. Not a Verus model.
#![forbid(unsafe_code)]
use igata_guest::{Instance, Limits, Trap};

fn main() {
    for raw in [0, 1, u32::MAX as u64, 1u64 << 32, u64::MAX] {
        for fuel in [0u64, 8, 9, 10, 11, 100] {
            let mut vm = Instance::new((), Limits::default()).unwrap();
            vm.rt.limits.fuel = fuel;
            let actual = vm.invoke("chain", &[raw]);
            if fuel < 10 {
                assert_eq!(actual, Err(Trap::FuelExhausted));
                assert_eq!(vm.rt.limits.fuel, if fuel < 9 { fuel } else { 0 });
            } else {
                assert_eq!(actual, Ok(vec![raw as u32 as u64]));
                assert_eq!(vm.rt.limits.fuel, fuel - 10);
            }
        }
    }
    println!("ordinary Cargo consumer: 30 result/fuel cases pass");
}
