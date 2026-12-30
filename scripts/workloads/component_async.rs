use igata_guest::{ComponentValue as V, Instance, Limits};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let label = std::env::args().nth(1).expect("benchmark label");
    let mut vm = Instance::new((), Limits::default()).unwrap();
    let args = [V::Unsigned(50_000)];
    for export in ["write", "increment"] {
        let mut nanos = [0; 31];
        for sample in 0..nanos.len() + 5 {
            vm.rt.limits.fuel = Limits::default().fuel;
            let start = Instant::now();
            let result = vm.invoke_component(export, black_box(&args)).unwrap();
            let elapsed = start.elapsed().as_nanos();
            assert_eq!(result.as_ref(), Some(&args[0]));
            if sample >= 5 {
                nanos[sample - 5] = elapsed;
            }
        }
        nanos.sort_unstable();
        println!("{label} {export} median_ns={}", nanos[nanos.len() / 2]);
    }
}
