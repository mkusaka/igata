use igata_guest::{Instance, Limits};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let label = std::env::args().nth(1).expect("benchmark label");
    let mut vm = Instance::new((), Limits::default()).unwrap();
    let mut nanos = [0; 31];
    for sample in 0..nanos.len() + 5 {
        let start = Instant::now();
        for _ in 0..1024 {
            let (reader, writer) = vm.component_channel(black_box("take"), 0).unwrap();
            vm.component_close(reader).unwrap();
            vm.component_close(writer).unwrap();
        }
        let elapsed = start.elapsed().as_nanos();
        if sample >= 5 {
            nanos[sample - 5] = elapsed;
        }
    }
    nanos.sort_unstable();
    println!("{label} channels=513 median_ns={}", nanos[nanos.len() / 2]);
}
