//! Ordinary Rust consumer; generated guest is a normal dependency.
#![forbid(unsafe_code)]
use igata_guest::{Instance, Limits, Trap};

const OPERATION: &str = "@OP@";

fn expected(left: u32, right: u32) -> u32 {
    match OPERATION {
        "add" => left.wrapping_add(right),
        "mul" => left.wrapping_mul(right),
        "and" => left & right,
        "rotl" => left.rotate_left(right),
        _ => unreachable!(),
    }
}

fn main() {
    for left in [0u64, 1, 0x8000_0000, u32::MAX as u64, 1u64 << 32, u64::MAX] {
        for right in [0u64, 1, 31, 32, 64, u32::MAX as u64, u64::MAX] {
            for fuel in [0u64, 2, 3, 4, 5, 100] {
                let mut vm = Instance::new((), Limits::default()).unwrap();
                vm.rt.limits.fuel = fuel;
                let actual = vm.invoke(OPERATION, &[left, right]);
                if fuel < 4 {
                    assert_eq!(actual, Err(Trap::FuelExhausted));
                    assert_eq!(vm.rt.limits.fuel, if fuel < 3 { fuel } else { 0 });
                } else {
                    assert_eq!(actual, Ok(vec![expected(left as u32, right as u32) as u64]));
                    assert_eq!(vm.rt.limits.fuel, fuel - 4);
                }
            }
        }
    }
    println!("{OPERATION}: 252 ordinary result/fuel cases pass");
}
