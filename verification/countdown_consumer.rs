//! Ordinary consumer of the actual fuel-batched countdown.
#![forbid(unsafe_code)]
use igata_guest::{Instance, Limits, Trap};

fn expected(input: u64, fuel: u64) -> (Result<Vec<u64>, Trap>, u64) {
    let n = input as u32 as u64;
    if fuel < 4 {
        return (Err(Trap::FuelExhausted), fuel);
    }
    let available = fuel - 4;
    let done = n.min(available / 12);
    let rest = available - done * 12;
    if done < n {
        return (Err(Trap::FuelExhausted), if rest < 3 { rest } else { rest - 3 });
    }
    if rest >= 5 {
        (Ok(vec![n]), rest - 5)
    } else {
        (Err(Trap::FuelExhausted), if rest < 3 { rest } else { 0 })
    }
}

fn main() {
    let fixed = [0u64, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13,
        15, 16, 17, 100, 800, 1000];
    let mut cases = 0;
    for raw in [0u64, 1, 2, 63, 64, 65, 127, 128, 1000,
                1u64 << 32, (1u64 << 32) + 65, u64::MAX] {
        let n = raw as u32 as u64;
        let mut fuels = fixed.to_vec();
        // Never execute billions of iterations for the maximum word.
        if n <= 1000 {
            let total = 12 * n + 9;
            fuels.extend([total - 1, total, total + 1]);
        }
        for fuel in fuels {
            let mut vm = Instance::new((), Limits::default()).unwrap();
            vm.rt.limits.fuel = fuel;
            let (result, remaining) = expected(raw, fuel);
            assert_eq!(vm.invoke("loop", &[raw]), result, "raw={raw} fuel={fuel}");
            assert_eq!(vm.rt.limits.fuel, remaining, "raw={raw} fuel={fuel}");
            cases += 1;
        }
    }
    assert_eq!(cases, 273);
    println!("countdown: {cases} ordinary result/fuel cases pass");
}
