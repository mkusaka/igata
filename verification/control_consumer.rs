//! Ordinary consumer of the exact br_if triangle emitted guest.
#![forbid(unsafe_code)]
use igata_guest::{Instance, Limits, Trap};

fn main() {
    for raw in [0u64, 1, u32::MAX as u64, 1u64 << 32, u64::MAX] {
        let taken = raw as u32 != 0;
        let cost = if taken { 5 } else { 8 };
        for fuel in 0u64..=10 {
            let mut vm = Instance::new((), Limits::default()).unwrap();
            vm.rt.limits.fuel = fuel;
            let actual = vm.invoke("branch", &[raw]);
            if fuel >= cost {
                assert_eq!(actual, Ok(vec![if taken { 41 } else { 7 }]));
                assert_eq!(vm.rt.limits.fuel, fuel - cost);
            } else {
                assert_eq!(actual, Err(Trap::FuelExhausted));
                let left = if fuel < 4 {
                    fuel
                } else if !taken && fuel < 7 {
                    fuel - 4
                } else {
                    0
                };
                assert_eq!(vm.rt.limits.fuel, left);
            }
        }
    }
    println!("br_if: 55 ordinary result/fuel cases pass");
}
