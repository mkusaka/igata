use igata_guest::{Instance, Limits};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let label = std::env::args().nth(1).expect("benchmark label");
    for count in [2, 64, 512] {
        let mut vm = Instance::new((), Limits::default()).unwrap();
        let pairs: Vec<_> = (0..count)
            .map(|i| vm.component_channel(&format!("node{i}#take"), 0).unwrap())
            .collect();
        let mut nanos = [0; 31];
        for sample in 0..nanos.len() + 5 {
            let start = Instant::now();
            for i in 0..1024 {
                let reader = black_box(pairs[count - 2 + (i & 1)].0);
                assert!(vm.component_read(reader, 1).unwrap().is_pending());
            }
            let elapsed = start.elapsed().as_nanos();
            if sample >= 5 {
                nanos[sample - 5] = elapsed;
            }
        }
        nanos.sort_unstable();
        println!(
            "{label} endpoints={count} median_ns={}",
            nanos[nanos.len() / 2]
        );
        for (reader, writer) in pairs {
            vm.component_close(reader).unwrap();
            vm.component_close(writer).unwrap();
        }
    }
}
