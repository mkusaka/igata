use igata_guest::{ComponentValue as V, Instance, Limits};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let label = std::env::args().nth(1).expect("benchmark label");
    for (size, same) in [(0, 0), (64, 0), (4096, 0), (64, 1), (512, 1), (4096, 1)] {
        let mut vm = Instance::new((), Limits::default()).unwrap();
        vm.invoke_component("prepare", &[V::Unsigned(size), V::Unsigned(same)])
            .unwrap();
        let args = [V::Unsigned(1024)];
        let mut nanos = [0; 31];
        for sample in 0..nanos.len() + 5 {
            vm.rt.limits.fuel = Limits::default().fuel;
            let start = Instant::now();
            let result = vm.invoke_component("poll", black_box(&args)).unwrap();
            let elapsed = start.elapsed().as_nanos();
            assert_eq!(result, None);
            if sample >= 5 {
                nanos[sample - 5] = elapsed;
            }
        }
        nanos.sort_unstable();
        println!(
            "{label} extra={size} same_set={same} median_ns={}",
            nanos[nanos.len() / 2]
        );
    }
}
